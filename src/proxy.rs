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

pub async fn proxy_handler(
    State(state): State<Arc<AppState>>,
    req: axum::extract::Request,
) -> Response {
    let start = Instant::now();
    let method = req.method().clone();
    let path = req.uri().path().to_string();

    let (parts, body) = req.into_parts();

    let body_bytes = match axum::body::to_bytes(body, 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(e) => {
            tracing::error!("Failed to read request body: {e}");
            return protocol::anthropic_error_response(
                &protocol::invalid_request_error("Failed to read request body"),
                StatusCode::BAD_REQUEST,
            );
        }
    };

    // Return 400 for empty body (e.g. health checks or preflight requests)
    if body_bytes.is_empty() {
        return protocol::anthropic_error_response(
            &protocol::invalid_request_error("Request body is empty"),
            StatusCode::BAD_REQUEST,
        );
    }

    // Parse request as Anthropic format
    let anthropic_req: AnthropicRequest = match serde_json::from_slice(&body_bytes) {
        Ok(req) => req,
        Err(e) => {
            tracing::warn!("Failed to parse Anthropic request: {e}");
            return protocol::anthropic_error_response(
                &protocol::invalid_request_error(&format!("Invalid request format: {e}")),
                StatusCode::BAD_REQUEST,
            );
        }
    };

    // Store original model name for response
    let original_model = anthropic_req.model.clone();

    // Check if streaming is requested
    let is_stream = anthropic_req.stream == Some(true);

    // Convert Anthropic request to OpenAI format
    let openai_req = match protocol::anthropic_to_openai_request(
        anthropic_req,
        &state.config.model_mapping,
    ) {
        Ok(req) => req,
        Err(err) => {
            return protocol::anthropic_error_response(&err, StatusCode::BAD_REQUEST);
        }
    };

    // Serialize OpenAI request
    let openai_body = serde_json::to_vec(&openai_req).unwrap();
    tracing::debug!(
        "OpenAI request body: {}",
        String::from_utf8_lossy(&openai_body)
    );

    // Build forwarded URL: rewrite /v1/messages -> /v1/chat/completions
    let backend_url = state.config.backend.url.trim_end_matches('/');
    let forward_path = parts.uri.path().replace("/v1/messages", "/v1/chat/completions");
    let forward_url = format!("{}{}", backend_url, forward_path);

    // Transform headers: remove Anthropic-specific, add Authorization Bearer
    let mut headers = reqwest::header::HeaderMap::new();
    let mut api_key: Option<String> = None;

    for (name, value) in parts.headers.iter() {
        let name_str = name.as_str();
        // Skip hop-by-hop and Anthropic-specific headers
        if name_str == "host"
            || name_str == "anthropic-version"
            || name_str == "x-api-key"
        {
            // Capture x-api-key value for Bearer token conversion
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

    // Set Authorization header from captured x-api-key
    if let Some(key) = api_key {
        if let Ok(auth_value) =
            reqwest::header::HeaderValue::from_str(&format!("Bearer {}", key))
        {
            headers.insert(reqwest::header::AUTHORIZATION, auth_value);
        }
    }

    // Ensure content-type is set
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/json"),
    );

    let result = state
        .http_client
        .request(method.clone(), &forward_url)
        .headers(headers)
        .body(openai_body)
        .send()
        .await;

    match result {
        Ok(resp) => {
            let status = resp.status();
            let elapsed = start.elapsed();
            tracing::info!(
                "method={} path={} forward_path={} status={} elapsed={:?} stream={}",
                method,
                path,
                forward_path,
                status.as_u16(),
                elapsed,
                is_stream,
            );

            // Log backend error body for debugging
            if !status.is_success() {
                let error_body = resp.bytes().await.unwrap_or_default();
                let error_str = String::from_utf8_lossy(&error_body);
                tracing::warn!(
                    "Backend error response (status={}): {}",
                    status.as_u16(),
                    error_str
                );
                let status_code = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
                let error = protocol::openai_error_to_anthropic(status.as_u16(), &error_str);
                return protocol::anthropic_error_response(&error, status_code);
            }

            // Streaming path: convert OpenAI SSE to Anthropic SSE
            if is_stream && status.is_success() {
                let stream =
                    crate::streaming::create_anthropic_stream(resp, original_model);
                let sse = Sse::new(stream).keep_alive(
                    axum::response::sse::KeepAlive::new()
                        .interval(Duration::from_secs(30)),
                );
                return sse.into_response();
            }

            // Non-streaming path: read full body and convert
            let body_bytes = resp.bytes().await.unwrap_or_default();
            let body_str = String::from_utf8_lossy(&body_bytes);

            if status.is_success() {
                // Parse OpenAI response and convert to Anthropic format
                match serde_json::from_str::<crate::types::OpenAIResponse>(&body_str) {
                    Ok(openai_resp) => {
                        let anthropic_resp =
                            protocol::openai_to_anthropic_response(&openai_resp, &original_model);
                        let response_body = serde_json::to_string(&anthropic_resp)
                            .unwrap_or_else(|e| {
                                tracing::error!("Failed to serialize Anthropic response: {e}");
                                r#"{"type":"error","error":{"type":"api_error","message":"Internal serialization error"}}"#.to_string()
                            });
                        (
                            StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "application/json")],
                            response_body,
                        )
                            .into_response()
                    }
                    Err(e) => {
                        tracing::error!("Failed to parse OpenAI response: {e}");
                        protocol::anthropic_error_response(
                            &protocol::backend_unreachable_error(
                                "Failed to parse backend response",
                            ),
                            StatusCode::BAD_GATEWAY,
                        )
                    }
                }
            } else {
                // Non-200: convert error to Anthropic format
                let status_code =
                    StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
                let error = protocol::openai_error_to_anthropic(status.as_u16(), &body_str);
                protocol::anthropic_error_response(&error, status_code)
            }
        }
        Err(e) => {
            let elapsed = start.elapsed();
            if e.is_timeout() {
                tracing::error!(
                    "method={} path={} error=timeout elapsed={:?}",
                    method,
                    path,
                    elapsed
                );
            } else if e.is_connect() {
                tracing::error!(
                    "method={} path={} error=connection_failed ({}) elapsed={:?}",
                    method,
                    path,
                    e,
                    elapsed
                );
            } else {
                tracing::error!(
                    "method={} path={} error={} elapsed={:?}",
                    method,
                    path,
                    e,
                    elapsed
                );
            }
            protocol::anthropic_error_response(
                &protocol::backend_unreachable_error(&e.to_string()),
                StatusCode::BAD_GATEWAY,
            )
        }
    }
}
