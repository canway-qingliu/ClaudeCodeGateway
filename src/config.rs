use serde::Deserialize;
use std::collections::HashMap;

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    8080
}

#[derive(Deserialize, Clone, Debug)]
pub struct Config {
    pub server: ServerConfig,
    pub backend: BackendConfig,
    #[serde(default)]
    pub model_mapping: HashMap<String, String>,
    #[serde(default)]
    pub logging: LoggingConfig,
    #[serde(default)]
    pub proxy: ProxyConfig,
}

#[derive(Deserialize, Clone, Debug)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
}

#[derive(Deserialize, Clone, Debug)]
pub struct BackendConfig {
    pub url: String,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct LoggingConfig {
    pub log_file: Option<String>,
}

#[derive(Deserialize, Clone, Debug, Default)]
pub struct ProxyConfig {
    pub url: Option<String>,
}

impl Config {
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let mut config: Config = toml::from_str(&content)?;

        if let Ok(v) = std::env::var("PROXY_BACKEND_URL") {
            config.backend.url = v;
        }
        if let Ok(v) = std::env::var("PROXY_PORT") {
            config.server.port = v.parse()?;
        }
        if let Ok(v) = std::env::var("PROXY_HOST") {
            config.server.host = v;
        }
        if let Ok(v) = std::env::var("PROXY_LOG_FILE") {
            config.logging.log_file = Some(v);
        }

        Ok(config)
    }

    pub fn socket_addr(&self) -> String {
        format!("{}:{}", self.server.host, self.server.port)
    }
}
