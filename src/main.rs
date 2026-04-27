mod config;

use clap::Parser;
use tracing::info;

#[derive(Parser)]
#[command(name = "anthropic-proxy", about = "Anthropic-to-OpenAI protocol proxy")]
struct Cli {
    /// Path to config file
    #[arg(short = 'c', long = "config")]
    config: String,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().init();

    let cli = Cli::parse();

    match config::Config::load(&cli.config) {
        Ok(cfg) => {
            info!(
                "Config loaded: {}:{}, backend={}, mappings={}",
                cfg.server.host,
                cfg.server.port,
                cfg.backend.url,
                cfg.model_mapping.len()
            );
        }
        Err(e) => {
            tracing::error!("Failed to load config: {e}");
            std::process::exit(1);
        }
    }
}
