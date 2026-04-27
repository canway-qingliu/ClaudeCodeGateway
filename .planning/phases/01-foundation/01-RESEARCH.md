# Phase 1 Research: Foundation

**Researched:** 2026-04-27
**Phase:** 01-foundation

## Research Summary

This research covers the technical implementation details for Phase 1: Foundation of the Anthropic-to-OpenAI Protocol Proxy.

## 1. Axum Project Setup

### Cargo.toml Dependencies
```toml
[dependencies]
axum = "0.8"
tokio = { version = "1", features = ["full"] }
reqwest = { version = "0.12", features = ["stream"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
toml = "0.8"
clap = { version = "4", features = ["derive"] }
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter", "fmt"] }
tracing-appender = "0.2"
tower = "0.5"
tower-http = { version = "0.6", features = ["cors", "trace"] }
```

### Basic Axum Server Structure
```rust
use axum::{Router, routing::post, routing::get};
use std::net::SocketAddr;

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/v1/messages", post(proxy_handler))
        .route("/health", get(health_handler));

    let addr = SocketAddr::from(([0, 0, 0, 0], config.port));
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
```

## 2. HTTP Proxy Pattern in Axum

### Pass-through Proxy
For Phase 1 (pure pass-through), the proxy needs to:
1. Receive the full HTTP request (headers + body)
2. Forward it to the backend with minimal changes
3. Return the backend's response to the client

```rust
use axum::{extract::Request, body::Body};
use reqwest::Client;

async fn proxy_handler(
    req: Request,
    State(state): State<AppState>,
) -> impl IntoResponse {
    // Build forwarded request
    let backend_url = format!("{}{}", state.backend_url, req.uri());
    let forwarded = state.http_client
        .request(req.method().clone(), &backend_url)
        .headers(req.headers().clone())
        .body(req.into_body())
        .send()
        .await;

    // Return response
    match forwarded {
        Ok(resp) => {
            let status = resp.status();
            let headers = resp.headers().clone();
            let body = resp.bytes().await.unwrap();
            (status, headers, body).into_response()
        }
        Err(e) => StatusCode::BAD_GATEWAY.into_response()
    }
}
```

### Key consideration: Streaming readiness
Phase 1 is non-streaming pass-through, but Phase 3 needs SSE streaming. Use `reqwest` with `stream` feature enabled now, and use `axum::body::Body` (which supports streaming) so the architecture supports streaming later without major restructuring.

## 3. TOML Config Parsing

### Config Structure
```rust
use serde::Deserialize;

#[derive(Deserialize, Clone)]
pub struct Config {
    pub server: ServerConfig,
    pub backend: BackendConfig,
    #[serde(default)]
    pub model_mapping: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub logging: LoggingConfig,
}

#[derive(Deserialize, Clone)]
pub struct ServerConfig {
    pub host: String,  // default "0.0.0.0"
    pub port: u16,     // default 8080
}

#[derive(Deserialize, Clone)]
pub struct BackendConfig {
    pub url: String,   // e.g., "https://api.openai.com"
}

#[derive(Deserialize, Clone)]
pub struct LoggingConfig {
    pub log_file: Option<String>,  // e.g., "logs/proxy.log"
}
```

### Environment Variable Override
Use `std::env::var` to check for overrides after loading TOML:
```rust
impl Config {
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let mut config: Config = toml::from_str(&content)?;
        // Env var overrides
        if let Ok(url) = std::env::var("PROXY_BACKEND_URL") {
            config.backend.url = url;
        }
        if let Ok(port) = std::env::var("PROXY_PORT") {
            config.server.port = port.parse()?;
        }
        Ok(config)
    }
}
```

### Sample config.toml
```toml
[server]
host = "0.0.0.0"
port = 8080

[backend]
url = "https://your-gateway.example.com"

[logging]
log_file = "logs/proxy.log"

[model_mapping]
"claude-sonnet-4-6" = "gpt-4o"
"claude-opus-4-7" = "gpt-4o"
```

## 4. CLI Arguments with clap

```rust
use clap::Parser;

#[derive(Parser)]
#[command(name = "anthropic-proxy", about = "Anthropic-to-OpenAI protocol proxy")]
struct Cli {
    /// Path to config file
    #[arg(short = 'c', long = "config", default_value = "config.toml")]
    config: String,

    /// Override server port
    #[arg(short = 'p', long = "port")]
    port: Option<u16>,

    /// Override backend URL
    #[arg(short = 'b', long = "backend")]
    backend: Option<String>,
}
```

## 5. Logging Setup

### Plain Text + File with tracing
```rust
use tracing_subscriber::{fmt, EnvFilter};
use tracing_appender::non_blocking::WorkerGuard;

fn setup_logging(config: &LoggingConfig) -> Option<WorkerGuard> {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"));

    if let Some(log_path) = &config.log_file {
        let parent = std::path::Path::new(log_path).parent().unwrap();
        std::fs::create_dir_all(parent).ok();
        let file = std::fs::File::create(log_path).unwrap();
        let (non_blocking, guard) = tracing_appender::non_blocking(file);

        // stdout + file
        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer().with_writer(std::io::stdout))
            .with(fmt::layer().with_writer(non_blocking).with_ansi(false))
            .init();

        Some(guard)
    } else {
        // stdout only
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .init();
        None
    }
}
```

## 6. Graceful Shutdown

```rust
use tokio::signal;

async fn shutdown_signal() {
    signal::ctrl_c().await.expect("Failed to install Ctrl+C handler");
    tracing::info!("Shutdown signal received, draining connections...");
}

// In main:
axum::serve(listener, app)
    .with_graceful_shutdown(shutdown_signal())
    .await
    .unwrap();
```

## 7. Model Name Mapping

### In proxy handler
```rust
fn map_model_name(model: &str, mapping: &HashMap<String, String>) -> String {
    mapping.get(model).cloned().unwrap_or_else(|| model.to_string())
}
```

For Phase 1 (pure pass-through), model mapping is applied by:
1. Parse the request body as JSON
2. Replace the `model` field if it exists in the mapping
3. Forward the modified request

This is the ONLY transformation in Phase 1 — everything else passes through unchanged.

## 8. Health Check Endpoint

```rust
async fn health_handler() -> &'static str {
    "OK"
}
```

## Build Order for Phase 1

1. **Cargo project init** — `cargo init`, add dependencies to Cargo.toml
2. **Config module** — Config struct, TOML parsing, env var override, sample config.toml
3. **Server module** — Axum router with /v1/messages and /health routes
4. **Proxy module** — Request forwarding with reqwest, model name mapping
5. **Main entry** — CLI parsing, config loading, logging setup, graceful shutdown
6. **Logging** — Request/response logging middleware or inline in proxy handler
7. **Testing** — Manual test with curl or unit tests

## Key Risks & Mitigations

| Risk | Mitigation |
|------|------------|
| Axum 0.8 API changes | Pin exact version, check docs |
| reqwest body streaming | Use `Body::from_stream` for forward compat |
| Config file not found | Clear error message, support env-only fallback |
| Backend unreachable | Return 502 Bad Gateway with clear error |

---
*Phase 1 research: 2026-04-27*
