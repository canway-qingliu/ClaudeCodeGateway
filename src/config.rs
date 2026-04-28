use serde::Deserialize;
use std::collections::HashMap;

fn default_host() -> String {
    "127.0.0.1".to_string()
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
        config.apply_env_overrides()?;

        Ok(config)
    }

    pub fn load_optional(path: Option<&str>) -> Result<Self, Box<dyn std::error::Error>> {
        let mut config = if let Some(path) = path {
            let content = std::fs::read_to_string(path)?;
            toml::from_str(&content)?
        } else if std::path::Path::new("config.toml").exists() {
            let content = std::fs::read_to_string("config.toml")?;
            toml::from_str(&content)?
        } else {
            Self::from_env()?
        };
        config.apply_env_overrides()?;

        Ok(config)
    }

    fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        let backend_url =
            std::env::var("PROXY_BACKEND_URL").or_else(|_| std::env::var("OPENAI_BASE_URL"))?;

        Ok(Config {
            server: ServerConfig {
                host: default_host(),
                port: default_port(),
            },
            backend: BackendConfig { url: backend_url },
            model_mapping: HashMap::new(),
            logging: LoggingConfig::default(),
            proxy: ProxyConfig::default(),
        })
    }

    fn apply_env_overrides(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Ok(v) = std::env::var("PROXY_BACKEND_URL") {
            self.backend.url = v;
        } else if let Ok(v) = std::env::var("OPENAI_BASE_URL") {
            self.backend.url = v;
        }
        if let Ok(v) = std::env::var("PROXY_PORT") {
            self.server.port = v.parse()?;
        }
        if let Ok(v) = std::env::var("PROXY_HOST") {
            self.server.host = v;
        }
        if let Ok(v) = std::env::var("PROXY_LOG_FILE") {
            self.logging.log_file = Some(v);
        }
        if let Ok(v) = std::env::var("PROXY_URL") {
            self.proxy.url = Some(v);
        }

        Ok(())
    }

    pub fn socket_addr(&self) -> String {
        format!("{}:{}", self.server.host, self.server.port)
    }
}
