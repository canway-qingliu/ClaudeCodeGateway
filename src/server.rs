use crate::proxy::{proxy_handler, AppState};
use axum::Router;
use axum::routing::{get, post};
use std::sync::Arc;

pub fn create_app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/v1/messages", post(proxy_handler))
        .route("/health", get(health_handler))
        .with_state(state)
}

pub async fn health_handler() -> &'static str {
    "OK"
}
