use crate::config::{GooseConfig, GooseProvider, OllamaConfig};
use anyhow::Result;
use bollard::Docker;
use bollard::container::{
    Config, CreateContainerOptions, ListContainersOptions, LogsOptions, RemoveContainerOptions,
    StartContainerOptions, StopContainerOptions,
};
use futures::StreamExt;
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use tracing::{error, info};

// Mnemonic word lists for generating memorable container IDs
const ADJECTIVES: &[&str] = &[
    "swift", "bright", "calm", "bold", "keen", "warm", "cool", "fair", "quick", "smart", "fresh",
    "clear", "sharp", "prime", "noble", "vivid",
];

const NOUNS: &[&str] = &[
    "fox", "owl", "bear", "wolf", "hawk", "lynx", "pike", "crow", "hare", "dove", "seal", "deer",
    "wren", "moth", "crab", "swan",
];

/// Generate a mnemonic container ID like "swift-fox-42"
pub fn generate_mnemonic_id() -> String {
    let mut rng = rand::rng();
    let adj = ADJECTIVES[rng.random_range(0..ADJECTIVES.len())];
    let noun = NOUNS[rng.random_range(0..NOUNS.len())];
    let num: u16 = rng.random_range(10..100);
    format!("{}-{}-{}", adj, noun, num)
}

#[derive(Clone)]
pub struct ContainerManager {
    docker: Docker,
    orchestrator_url: String,
    ollama_config: OllamaConfig,
    goose_config: GooseConfig,
}

#[derive(Debug, Clone)]
pub struct SpawnConfig {
    pub task_id: String,
    pub image: String,
    pub system_prompt: String,
    pub goal: String,
    pub env_vars: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub created: i64,
    pub port: Option<u16>,
}

impl ContainerManager {
    pub async fn new(
        orchestrator_url: &str,
        ollama_config: OllamaConfig,
        goose_config: GooseConfig,
    ) -> Result<Self> {
        let docker = Docker::connect_with_local_defaults()?;

        // Verify connection
        docker.ping().await?;
        info!("Connected to Docker daemon");

        Ok(Self {
            docker,
            orchestrator_url: orchestrator_url.to_string(),
            ollama_config,
            goose_config,
        })
    }

    /// Spawn a new project container (generates its own mnemonic ID)
    pub async fn spawn_container(&self, config: SpawnConfig) -> Result<String> {
        let container_id = generate_mnemonic_id();
        self.spawn_container_with_id(&container_id, config).await?;
        Ok(container_id)
    }

    /// Spawn a new project container with a pre-generated ID
    pub async fn spawn_container_with_id(
        &self,
        container_id: &str,
        config: SpawnConfig,
    ) -> Result<()> {
        let container_name = format!("concierge-{}", container_id);

        info!(
            "Spawning container {} for task {}",
            container_name, config.task_id
        );

        // Convert localhost URLs to host.docker.internal for container access
        let container_ollama_url = self
            .ollama_config
            .url
            .replace("localhost", "host.docker.internal")
            .replace("127.0.0.1", "host.docker.internal");
        let container_orchestrator_url = self
            .orchestrator_url
            .replace("localhost", "host.docker.internal")
            .replace("127.0.0.1", "host.docker.internal");

        // Get effective provider and model from config
        let goose_provider = self.goose_config.provider.as_str();
        let goose_model = self.goose_config.effective_model(&self.ollama_config);

        // Build environment variables
        let mut env = vec![
            format!("ORCHESTRATOR_URL={}", container_orchestrator_url),
            format!("OLLAMA_URL={}", container_ollama_url),
            format!("TASK_ID={}", config.task_id),
            format!("CONTAINER_ID={}", container_id),
            format!("GOAL={}", config.goal),
            format!("GOOSE_PROVIDER={}", goose_provider),
            format!("GOOSE_MODEL={}", goose_model),
        ];

        // Pass through API keys based on provider
        match self.goose_config.provider {
            GooseProvider::Anthropic => {
                if let Ok(api_key) = std::env::var("ANTHROPIC_API_KEY") {
                    env.push(format!("ANTHROPIC_API_KEY={}", api_key));
                }
            }
            GooseProvider::Ollama => {
                // Ollama doesn't need an API key, but we pass the host URL
                env.push(format!("OLLAMA_HOST={}", container_ollama_url));
            }
        }

        // Add system prompt as env var (base64 encoded to handle special chars)
        let prompt_b64 = base64_encode(&config.system_prompt);
        env.push(format!("SYSTEM_PROMPT_B64={}", prompt_b64));

        // Add custom env vars
        for (k, v) in config.env_vars {
            env.push(format!("{}={}", k, v));
        }

        // Create output directory for this container
        let output_dir = format!(
            "{}/concierge/outputs/{}",
            std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string()),
            container_id
        );
        std::fs::create_dir_all(&output_dir).ok();

        // Allocate a port for the container's HTTP server (8000 + hash of container_id)
        let port_offset = container_id
            .bytes()
            .fold(0u16, |acc, b| acc.wrapping_add(b as u16))
            % 1000;
        let host_port = 9000 + port_offset;

        let host_config = bollard::models::HostConfig {
            // Allow container to reach host services
            extra_hosts: Some(vec!["host.docker.internal:host-gateway".to_string()]),
            // Don't auto-remove so we can read logs after exit
            auto_remove: Some(false),
            // Resource limits
            memory: Some(2 * 1024 * 1024 * 1024), // 2GB
            cpu_period: Some(100000),
            cpu_quota: Some(100000), // 1 CPU
            // Mount output directory to persist files
            binds: Some(vec![format!("{}:/workspace/output", output_dir)]),
            // Expose port 8000 for the HTTP server
            port_bindings: Some(std::collections::HashMap::from([(
                "8000/tcp".to_string(),
                Some(vec![bollard::models::PortBinding {
                    host_ip: Some("0.0.0.0".to_string()),
                    host_port: Some(host_port.to_string()),
                }]),
            )])),
            ..Default::default()
        };

        let container_config = Config {
            image: Some(config.image.clone()),
            env: Some(env),
            host_config: Some(host_config),
            labels: Some(HashMap::from([
                ("concierge.task_id".to_string(), config.task_id.clone()),
                (
                    "concierge.container_id".to_string(),
                    container_id.to_string(),
                ),
            ])),
            // Expose port 8000 for the HTTP server
            exposed_ports: Some(HashMap::from([("8000/tcp".to_string(), HashMap::new())])),
            ..Default::default()
        };

        let options = CreateContainerOptions {
            name: &container_name,
            platform: None,
        };

        // Create the container
        let response = self
            .docker
            .create_container(Some(options), container_config)
            .await?;

        info!("Created container: {}", response.id);

        // Start the container
        self.docker
            .start_container(&response.id, None::<StartContainerOptions<String>>)
            .await?;

        info!("Started container: {}", response.id);

        Ok(())
    }

    /// Stop a running container
    pub async fn stop_container(&self, container_id: &str) -> Result<()> {
        let filters: HashMap<String, Vec<String>> = HashMap::from([(
            "label".to_string(),
            vec![format!("concierge.container_id={}", container_id)],
        )]);

        let options = ListContainersOptions {
            filters,
            ..Default::default()
        };

        let containers = self.docker.list_containers(Some(options)).await?;

        if let Some(container) = containers.first()
            && let Some(id) = &container.id
        {
            info!("Stopping container: {}", id);
            self.docker
                .stop_container(id, Some(StopContainerOptions { t: 10 }))
                .await?;
        }

        Ok(())
    }

    /// Get logs from a container
    pub async fn get_logs(&self, container_id: &str, tail: usize) -> Result<Vec<String>> {
        let filters: HashMap<String, Vec<String>> = HashMap::from([(
            "label".to_string(),
            vec![format!("concierge.container_id={}", container_id)],
        )]);

        let options = ListContainersOptions {
            filters,
            all: true,
            ..Default::default()
        };

        let containers = self.docker.list_containers(Some(options)).await?;

        if let Some(container) = containers.first()
            && let Some(id) = &container.id
        {
            let log_options = LogsOptions::<String> {
                stdout: true,
                stderr: true,
                tail: tail.to_string(),
                ..Default::default()
            };

            let mut logs = self.docker.logs(id, Some(log_options));
            let mut lines = Vec::new();

            while let Some(result) = logs.next().await {
                match result {
                    Ok(output) => {
                        lines.push(output.to_string());
                    }
                    Err(e) => {
                        error!("Error reading logs: {}", e);
                        break;
                    }
                }
            }

            return Ok(lines);
        }

        Ok(Vec::new())
    }

    /// List all concierge containers
    pub async fn list_containers(&self) -> Result<Vec<ContainerInfo>> {
        let filters: HashMap<String, Vec<String>> =
            HashMap::from([("label".to_string(), vec!["concierge.task_id".to_string()])]);

        let options = ListContainersOptions {
            filters,
            all: true,
            ..Default::default()
        };

        let containers = self.docker.list_containers(Some(options)).await?;

        let mut result = Vec::new();
        for c in containers {
            let container_id = c
                .labels
                .as_ref()
                .and_then(|l| l.get("concierge.container_id"))
                .cloned()
                .unwrap_or_default();

            // Extract the mapped port for 8000/tcp
            let port = c.ports.as_ref().and_then(|ports| {
                ports.iter().find_map(|p| {
                    if p.private_port == 8000 {
                        p.public_port
                    } else {
                        None
                    }
                })
            });

            result.push(ContainerInfo {
                id: container_id,
                name: c
                    .names
                    .unwrap_or_default()
                    .first()
                    .cloned()
                    .unwrap_or_default(),
                image: c.image.unwrap_or_default(),
                status: c.status.unwrap_or_default(),
                created: c.created.unwrap_or(0),
                port,
            });
        }

        Ok(result)
    }

    /// Check if an image exists locally
    pub async fn image_exists(&self, image: &str) -> bool {
        self.docker.inspect_image(image).await.is_ok()
    }

    /// Remove a stopped container
    pub async fn remove_container(&self, container_id: &str) -> Result<()> {
        let filters: HashMap<String, Vec<String>> = HashMap::from([(
            "label".to_string(),
            vec![format!("concierge.container_id={}", container_id)],
        )]);

        let options = ListContainersOptions {
            filters,
            all: true,
            ..Default::default()
        };

        let containers = self.docker.list_containers(Some(options)).await?;

        if let Some(container) = containers.first()
            && let Some(id) = &container.id
        {
            self.docker
                .remove_container(
                    id,
                    Some(RemoveContainerOptions {
                        force: true,
                        ..Default::default()
                    }),
                )
                .await?;
        }

        Ok(())
    }
}

fn base64_encode(s: &str) -> String {
    const CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes = s.as_bytes();
    let mut result = Vec::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);

        result.push(CHARS[(b0 >> 2) as usize]);
        result.push(CHARS[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize]);

        if chunk.len() > 1 {
            result.push(CHARS[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize]);
        } else {
            result.push(b'=');
        }

        if chunk.len() > 2 {
            result.push(CHARS[(b2 & 0x3f) as usize]);
        } else {
            result.push(b'=');
        }
    }

    String::from_utf8(result).unwrap()
}
