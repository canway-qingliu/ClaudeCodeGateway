use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response, Sse};
use reqwest::Client;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::protocol;
use crate::types::AnthropicRequest;

pub struct AppState {
    pub config: crate::config::Config,
    pub http_client: Client,
}

fn generate_request_id() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    format!("{:08x}", (nanos & 0xFFFFFFFF) as u32)
}

fn error_chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut current = error.source();
    while let Some(source) = current {
        parts.push(source.to_string());
        current = source.source();
    }
    parts.join(": ")
}

fn response_preview(body: &[u8], max_chars: usize) -> String {
    String::from_utf8_lossy(body)
        .chars()
        .take(max_chars)
        .collect()
}

pub async fn proxy_handler(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
) -> Response {
    let start = Instant::now();
    let rid = generate_request_id();
    let method = req.method().clone();
    let path = req.uri().path().to_string();

    let (parts, body) = req.into_parts();

    let body_bytes = match axum::body::to_bytes(body, 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("[req:{rid}] Failed to read request body: {e}");
            return protocol::anthropic_error_response(
                &protocol::invalid_request_error("Failed to read request body"),
                StatusCode::BAD_REQUEST,
            );
        }
    };

    if body_bytes.is_empty() {
        tracing::debug!("[req:{rid}] Empty request body on {path}");
        return protocol::anthropic_error_response(
            &protocol::invalid_request_error("Request body is empty"),
            StatusCode::BAD_REQUEST,
        );
    }

    // ── Phase 1: Parse Anthropic request ──────────────────────────────────
    let t_parse_start = Instant::now();
    let anthropic_req: AnthropicRequest = match serde_json::from_slice(&body_bytes) {
        Ok(req) => req,
        Err(e) => {
            tracing::warn!("[req:{rid}] Failed to parse Anthropic request: {e}");
            tracing::debug!(
                "[req:{rid}] Raw body: {}",
                String::from_utf8_lossy(&body_bytes)
            );
            return protocol::anthropic_error_response(
                &protocol::invalid_request_error(&format!("Invalid request format: {e}")),
                StatusCode::BAD_REQUEST,
            );
        }
    };
    let t_parse = t_parse_start.elapsed();

    let original_model = anthropic_req.model.clone();
    let is_stream = anthropic_req.stream == Some(true);
    let msg_count = anthropic_req.messages.len();
    let has_tools = anthropic_req.tools.is_some();
    let tool_count = anthropic_req.tools.as_ref().map(|t| t.len()).unwrap_or(0);

    tracing::info!(
        "[req:{rid}] → {} {} (model={}, stream={}, msgs={}, tools={})",
        method,
        path,
        original_model,
        is_stream,
        msg_count,
        if has_tools {
            format!("{}", tool_count)
        } else {
            "none".to_string()
        }
    );

    // ── Phase 2: Convert to OpenAI format ─────────────────────────────────
    let t_convert_start = Instant::now();
    let openai_req =
        match protocol::anthropic_to_openai_request(anthropic_req, &state.config.model_mapping) {
            Ok(req) => req,
            Err(err) => {
                tracing::error!("[req:{rid}] Protocol conversion failed");
                return protocol::anthropic_error_response(&err, StatusCode::BAD_REQUEST);
            }
        };
    let openai_body = serde_json::to_vec(&openai_req).unwrap();
    let t_convert = t_convert_start.elapsed();

    tracing::debug!(
        "[req:{rid}] Converted: model→{} ({} bytes) in {:.1}ms",
        openai_req.model,
        openai_body.len(),
        t_parse.as_secs_f64() * 1000.0
    );
    tracing::debug!(
        "[req:{rid}] OpenAI request body:\n{}",
        String::from_utf8_lossy(&openai_body)
    );

    // ── Phase 3: Forward to backend ───────────────────────────────────────
    let backend_url = state.config.backend.url.trim_end_matches('/');
    let forward_path = parts
        .uri
        .path()
        .replace("/v1/messages", "/v1/chat/completions");
    let forward_url = format!("{}{}", backend_url, forward_path);

    let mut headers = reqwest::header::HeaderMap::new();
    let mut api_key: Option<String> = None;

    for (name, value) in parts.headers.iter() {
        let name_str = name.as_str();
        if matches!(
            name_str,
            "host"
                | "anthropic-version"
                | "x-api-key"
                | "content-length"
                | "connection"
                | "transfer-encoding"
                | "te"
                | "trailer"
                | "upgrade"
        ) {
            if name_str == "x-api-key" {
                if let Ok(v) = value.to_str() {
                    api_key = Some(v.to_string());
                }
            }
            continue;
        }
        if let Ok(k) = reqwest::header::HeaderName::from_bytes(name_str.as_bytes()) {
            headers.insert(k, value.clone());
        }
    }

    if let Some(key) = api_key {
        if let Ok(auth_value) = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", key)) {
            headers.insert(reqwest::header::AUTHORIZATION, auth_value);
        }
    }

    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/json"),
    );

    tracing::debug!(
        "[req:{rid}] → Backend: POST {} ({} bytes)",
        forward_url,
        openai_body.len()
    );

    if is_stream {
        let backend_method = reqwest::Method::from_bytes(method.as_str().as_bytes())
            .unwrap_or(reqwest::Method::POST);
        tracing::info!(
            "[req:{rid}] Streaming response opened immediately; backend request will run inside SSE body"
        );
        let stream = crate::streaming::create_anthropic_stream_from_request(
            state.http_client.clone(),
            backend_method,
            forward_url,
            headers,
            openai_body,
            original_model,
            rid.clone(),
        );
        let sse = Sse::new(stream)
            .keep_alive(axum::response::sse::KeepAlive::new().interval(Duration::from_secs(10)));
        return sse.into_response();
    }

    let t_backend_start = Instant::now();
    let result = state
        .http_client
        .request(method.clone(), &forward_url)
        .headers(headers)
        .body(openai_body.clone())
        .send()
        .await;

    match result {
        Ok(resp) => {
            let status = resp.status();
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("<missing>")
                .to_string();
            let t_backend = t_backend_start.elapsed();

            tracing::info!(
                "[req:{rid}] ← Backend: {} {} in {:.0}ms (content-type={})",
                status.as_u16(),
                status.canonical_reason().unwrap_or("Unknown"),
                t_backend.as_secs_f64() * 1000.0,
                content_type
            );

            // ── Backend error path ────────────────────────────────────────
            if !status.is_success() {
                let error_body = resp.bytes().await.unwrap_or_default();
                let error_str = String::from_utf8_lossy(&error_body);

                // Dump request body to file for debugging
                let dump_path = format!("/tmp/gsd-req-{}-{}.json", rid, status.as_u16());
                if std::fs::write(&dump_path, &openai_body).is_ok() {
                    tracing::warn!(
                        "[req:{rid}] Request body dumped to {dump_path} ({} bytes). Test with:\n  curl -X POST {forward_url} -H 'Content-Type: application/json' -H 'Authorization: Bearer $KEY' -d @{dump_path}",
                        openai_body.len()
                    );
                }

                tracing::warn!(
                    "[req:{rid}] Backend error response (status={}):\n{}",
                    status.as_u16(),
                    error_str
                );
                let total = start.elapsed();
                tracing::info!(
                    "[req:{rid}] ✗ Failed in {:.0}ms (parse={:.1}ms, convert={:.1}ms, backend={:.0}ms)",
                    total.as_secs_f64() * 1000.0,
                    t_parse.as_secs_f64() * 1000.0,
                    t_convert.as_secs_f64() * 1000.0,
                    t_backend.as_secs_f64() * 1000.0
                );
                let status_code =
                    StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
                let error = protocol::openai_error_to_anthropic(status.as_u16(), &error_str);
                return protocol::anthropic_error_response(&error, status_code);
            }

            // ── Non-streaming path ────────────────────────────────────────
            let body_bytes = resp.bytes().await.unwrap_or_default();
            let body_str = String::from_utf8_lossy(&body_bytes);

            tracing::debug!(
                "[req:{rid}] Backend response body ({} bytes):\n{}",
                body_bytes.len(),
                body_str
            );

            let t_response_start = Instant::now();
            match serde_json::from_str::<crate::types::OpenAIResponse>(&body_str) {
                Ok(openai_resp) => {
                    let anthropic_resp =
                        protocol::openai_to_anthropic_response(&openai_resp, &original_model);
                    let response_body = serde_json::to_string(&anthropic_resp)
                        .unwrap_or_else(|e| {
                            tracing::error!("[req:{rid}] Failed to serialize Anthropic response: {e}");
                            r#"{"type":"error","error":{"type":"api_error","message":"Internal serialization error"}}"#.to_string()
                        });
                    let t_response = t_response_start.elapsed();
                    let total = start.elapsed();

                    tracing::info!(
                        "[req:{rid}] ✓ Complete in {:.0}ms (parse={:.1}ms, convert={:.1}ms, backend={:.0}ms, response={:.1}ms)",
                        total.as_secs_f64() * 1000.0,
                        t_parse.as_secs_f64() * 1000.0,
                        t_convert.as_secs_f64() * 1000.0,
                        t_backend.as_secs_f64() * 1000.0,
                        t_response.as_secs_f64() * 1000.0
                    );

                    (
                        StatusCode::OK,
                        [(axum::http::header::CONTENT_TYPE, "application/json")],
                        response_body,
                    )
                        .into_response()
                }
                Err(e) => {
                    let dump_path = format!("/tmp/gsd-resp-{}-parse-error.bin", rid);
                    if std::fs::write(&dump_path, &body_bytes).is_ok() {
                        tracing::warn!(
                            "[req:{rid}] Backend response dumped to {dump_path} after parse error ({} bytes)",
                            body_bytes.len()
                        );
                    }
                    tracing::error!(
                        "[req:{rid}] Failed to parse OpenAI response: {e}; content-type={}; bytes={}; preview={:?}",
                        content_type,
                        body_bytes.len(),
                        response_preview(&body_bytes, 500)
                    );
                    let total = start.elapsed();
                    tracing::info!(
                        "[req:{rid}] ✗ Response parse failed in {:.0}ms",
                        total.as_secs_f64() * 1000.0
                    );
                    protocol::anthropic_error_response(
                        &protocol::backend_unreachable_error("Failed to parse backend response"),
                        StatusCode::BAD_GATEWAY,
                    )
                }
            }
        }
        Err(e) => {
            let t_backend = t_backend_start.elapsed();
            let total = start.elapsed();
            let error_detail = error_chain(&e);
            let dump_path = format!("/tmp/gsd-req-{}-send-error.json", rid);
            if std::fs::write(&dump_path, &openai_body).is_ok() {
                tracing::warn!(
                    "[req:{rid}] Request body dumped to {dump_path} after send error ({} bytes)",
                    openai_body.len()
                );
            }
            if e.is_timeout() {
                tracing::error!(
                    "[req:{rid}] Backend timeout after {:.0}ms: {}",
                    t_backend.as_secs_f64() * 1000.0,
                    error_detail
                );
            } else if e.is_connect() {
                tracing::error!(
                    "[req:{rid}] Backend connection failed in {:.0}ms: {}",
                    t_backend.as_secs_f64() * 1000.0,
                    error_detail
                );
            } else {
                tracing::error!(
                    "[req:{rid}] Backend request error in {:.0}ms: {}",
                    t_backend.as_secs_f64() * 1000.0,
                    error_detail
                );
            }
            tracing::info!(
                "[req:{rid}] ✗ Failed in {:.0}ms (parse={:.1}ms, convert={:.1}ms, backend={:.0}ms)",
                total.as_secs_f64() * 1000.0,
                t_parse.as_secs_f64() * 1000.0,
                t_convert.as_secs_f64() * 1000.0,
                t_backend.as_secs_f64() * 1000.0
            );
            protocol::anthropic_error_response(
                &protocol::backend_unreachable_error(&error_detail),
                StatusCode::BAD_GATEWAY,
            )
        }
    }
}
