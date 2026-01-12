use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_server")]
    pub server: ServerConfig,

    #[serde(default = "default_database")]
    pub database: DatabaseConfig,

    #[serde(default = "default_ollama")]
    pub ollama: OllamaConfig,

    #[serde(default = "default_goose")]
    pub goose: GooseConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_host")]
    pub host: String,

    #[serde(default = "default_port")]
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    #[serde(default = "default_db_path")]
    pub path: PathBuf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaConfig {
    #[serde(default = "default_ollama_url")]
    pub url: String,

    #[serde(default = "default_model")]
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum GooseProvider {
    #[default]
    Anthropic,
    Ollama,
}

impl GooseProvider {
    pub fn as_str(&self) -> &'static str {
        match self {
            GooseProvider::Anthropic => "anthropic",
            GooseProvider::Ollama => "ollama",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GooseConfig {
    #[serde(default)]
    pub provider: GooseProvider,

    /// Model to use. Defaults depend on provider:
    /// - anthropic: claude-haiku-4-5-20251001
    /// - ollama: uses ollama.model setting
    #[serde(default)]
    pub model: Option<String>,
}

fn default_server() -> ServerConfig {
    ServerConfig {
        host: default_host(),
        port: default_port(),
    }
}

fn default_host() -> String {
    "0.0.0.0".to_string()
}

fn default_port() -> u16 {
    8080
}

fn default_database() -> DatabaseConfig {
    DatabaseConfig {
        path: default_db_path(),
    }
}

fn default_db_path() -> PathBuf {
    directories::ProjectDirs::from("", "", "concierge")
        .map(|dirs| dirs.data_dir().join("concierge.db"))
        .unwrap_or_else(|| PathBuf::from("concierge.db"))
}

fn default_ollama() -> OllamaConfig {
    OllamaConfig {
        url: default_ollama_url(),
        model: default_model(),
    }
}

fn default_goose() -> GooseConfig {
    GooseConfig {
        provider: GooseProvider::default(),
        model: None,
    }
}

fn default_ollama_url() -> String {
    "http://localhost:11434".to_string()
}

fn default_model() -> String {
    "llama2-uncensored:7b".to_string()
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: default_server(),
            database: default_database(),
            ollama: default_ollama(),
            goose: default_goose(),
        }
    }
}

impl Default for GooseConfig {
    fn default() -> Self {
        default_goose()
    }
}

impl GooseConfig {
    /// Get the effective model based on provider and config
    pub fn effective_model(&self, ollama_config: &OllamaConfig) -> String {
        if let Some(ref model) = self.model {
            return model.clone();
        }
        match self.provider {
            GooseProvider::Anthropic => "claude-haiku-4-5-20251001".to_string(),
            GooseProvider::Ollama => ollama_config.model.clone(),
        }
    }
}

impl Config {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        // Check for explicit config path
        if let Some(p) = path {
            let content = std::fs::read_to_string(p)?;
            let config: Config = toml::from_str(&content)?;
            return Ok(config);
        }

        // Check standard locations
        let locations = [
            PathBuf::from("config.toml"),
            PathBuf::from("concierge.toml"),
            directories::ProjectDirs::from("", "", "concierge")
                .map(|dirs| dirs.config_dir().join("config.toml"))
                .unwrap_or_default(),
        ];

        for loc in &locations {
            if loc.exists() {
                let content = std::fs::read_to_string(loc)?;
                let config: Config = toml::from_str(&content)?;
                return Ok(config);
            }
        }

        // Return defaults
        Ok(Config::default())
    }
}
