use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use reqwest::Client;
use std::sync::Arc;
use std::time::Instant;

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
            return (StatusCode::BAD_REQUEST, Body::from("Failed to read body")).into_response();
        }
    };

    // Apply model name mapping
    let final_body = if let Ok(mut json) = serde_json::from_slice::<serde_json::Value>(&body_bytes) {
        if let Some(model) = json.get("model").and_then(|m| m.as_str()) {
            if let Some(mapped) = state.config.model_mapping.get(model) {
                json["model"] = serde_json::Value::String(mapped.clone());
            }
        }
        serde_json::to_vec(&json).unwrap_or_else(|_| body_bytes.to_vec())
    } else {
        body_bytes.to_vec()
    };

    // Build forwarded URL
    let backend_url = state.config.backend.url.trim_end_matches('/');
    let forward_url = format!("{}{}", backend_url, parts.uri);

    // Forward headers
    let mut headers = reqwest::header::HeaderMap::new();
    for (name, value) in parts.headers.iter() {
        if name == "host" {
            continue;
        }
        if let Ok(k) = reqwest::header::HeaderName::from_bytes(name.as_str().as_bytes()) {
            headers.insert(k, value.clone());
        }
    }

    let result = state
        .http_client
        .request(method.clone(), &forward_url)
        .headers(headers)
        .body(final_body)
        .send()
        .await;

    match result {
        Ok(resp) => {
            let status = resp.status();
            let elapsed = start.elapsed();
            tracing::info!(
                "method={} path={} status={} elapsed={:?}",
                method,
                path,
                status.as_u16(),
                elapsed
            );

            let status_code = StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let body = resp.bytes().await.unwrap_or_default();
            (status_code, Body::from(body.to_vec())).into_response()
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
            (
                StatusCode::BAD_GATEWAY,
                Body::from(format!(r#"{{"error":"backend unreachable: {e}"}}"#)),
            )
                .into_response()
        }
    }
}
