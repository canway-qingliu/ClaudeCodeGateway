mod config;
mod protocol;
mod proxy;
mod server;
mod streaming;
mod types;

use clap::Parser;
use proxy::AppState;
use std::net::SocketAddr;
use std::sync::Arc;
use tracing::info;

#[derive(Parser)]
#[command(
    name = "anthropic-proxy",
    about = "Local Anthropic-to-OpenAI protocol proxy"
)]
struct Cli {
    /// Path to config file. Defaults to ./config.toml when it exists.
    #[arg(short = 'c', long = "config")]
    config: Option<String>,
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();

    let config = match config::Config::load_optional(cli.config.as_deref()) {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!("Failed to load config: {e}");
            eprintln!("Set PROXY_BACKEND_URL or OPENAI_BASE_URL, or create config.toml from config.example.toml.");
            std::process::exit(1);
        }
    };

    // Initialize logging
    let _guard = init_logging(&config.logging);

    info!(
        "Starting proxy on {} (backend={})",
        config.socket_addr(),
        config.backend.url
    );

    let state = Arc::new(AppState {
        config: config.clone(),
        http_client: {
            let mut builder = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(300))
                .connect_timeout(std::time::Duration::from_secs(10))
                .http1_only();

            let proxy_url = config.proxy.url.clone().or_else(|| {
                std::env::var("HTTPS_PROXY")
                    .or_else(|_| std::env::var("ALL_PROXY"))
                    .or_else(|_| std::env::var("HTTP_PROXY"))
                    .ok()
            });

            if let Some(ref url) = proxy_url {
                if let Ok(proxy) = reqwest::Proxy::all(url.as_str()) {
                    info!("Using proxy: {url}");
                    builder = builder.proxy(proxy);
                }
            }

            builder.build().expect("Failed to build HTTP client")
        },
    });

    let app = server::create_app(state);

    let addr: SocketAddr = config.socket_addr().parse().unwrap();
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    info!("Proxy listening on {addr}");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .unwrap();

    info!("Proxy stopped");
}

fn init_logging(
    logging: &config::LoggingConfig,
) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    use tracing_subscriber::{fmt, prelude::*, EnvFilter};

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    if let Some(log_path) = &logging.log_file {
        if let Some(parent) = std::path::Path::new(log_path).parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let file = std::fs::File::create(log_path).expect("Failed to create log file");
        let (non_blocking, guard) = tracing_appender::non_blocking(file);

        tracing_subscriber::registry()
            .with(filter)
            .with(fmt::layer().with_writer(std::io::stdout))
            .with(fmt::layer().with_writer(non_blocking).with_ansi(false))
            .init();

        Some(guard)
    } else {
        tracing_subscriber::fmt().with_env_filter(filter).init();
        None
    }
}

async fn shutdown_signal() {
    tokio::signal::ctrl_c()
        .await
        .expect("Failed to install Ctrl+C handler");
    info!("Shutdown signal received, draining connections...");
}
