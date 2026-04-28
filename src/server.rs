use crate::proxy::{proxy_handler, AppState};
use axum::routing::get;
use axum::Router;
use std::sync::Arc;

pub fn create_app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(index_handler))
        .route("/health", get(health_handler))
        .fallback(proxy_handler)
        .with_state(state)
}

pub async fn index_handler() -> &'static str {
    "anthropic-proxy is running. Use /v1/messages as the Anthropic API endpoint."
}

pub async fn health_handler() -> &'static str {
    "OK"
}
