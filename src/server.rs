use crate::proxy::{proxy_handler, AppState};
use axum::Router;
use axum::routing::get;
use std::sync::Arc;

pub fn create_app(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health_handler))
        .fallback(proxy_handler)
        .with_state(state)
}

pub async fn health_handler() -> &'static str {
    "OK"
}
