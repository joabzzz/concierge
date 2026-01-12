mod agent;
mod config;
mod db;
mod docker;
mod http;
mod ollama;

use anyhow::Result;
use config::Config;
use sqlx::SqlitePool;
use std::sync::Arc;
use tokio::sync::mpsc;
use tracing::{error, info, warn};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub ollama: ollama::OllamaClient,
    pub task_tx: mpsc::Sender<String>,
    pub docker: Option<Arc<docker::ContainerManager>>,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Load .env file if present
    dotenvy::dotenv().ok();

    // Initialize logging
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new(
            std::env::var("RUST_LOG").unwrap_or_else(|_| "concierge=info,tower_http=debug".into()),
        ))
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Load config
    let config = Config::load(None)?;
    info!("Loaded configuration");
    info!("Database path: {:?}", config.database.path);
    info!("Ollama URL: {}", config.ollama.url);
    info!("Model: {}", config.ollama.model);

    // Initialize database
    let pool = db::init_pool(&config.database.path).await?;
    info!("Database initialized");

    // Seed default automations
    db::seed_default_automations(&pool).await?;

    // Initialize Ollama client
    let ollama = ollama::OllamaClient::new(&config.ollama.url, &config.ollama.model);

    // Check Ollama health
    match ollama.health_check().await {
        Ok(true) => info!("Ollama is healthy"),
        Ok(false) => error!("Ollama health check failed"),
        Err(e) => error!("Could not reach Ollama: {}", e),
    }

    // Log Goose configuration
    info!(
        "Goose provider: {} (model: {})",
        config.goose.provider.as_str(),
        config.goose.effective_model(&config.ollama)
    );

    // Initialize Docker (optional - continues without it)
    let orchestrator_url = format!("http://host.docker.internal:{}", config.server.port);
    let docker = match docker::ContainerManager::new(
        &orchestrator_url,
        config.ollama.clone(),
        config.goose.clone(),
    )
    .await
    {
        Ok(dm) => {
            info!("Docker connected");
            Some(Arc::new(dm))
        }
        Err(e) => {
            warn!("Docker not available: {} (container features disabled)", e);
            None
        }
    };

    // Create task processing channel
    let (task_tx, mut task_rx) = mpsc::channel::<String>(100);

    // Load system prompt
    let system_prompt = include_str!("../prompts/orchestrator.md").to_string();

    // Create orchestrator
    let orchestrator = Arc::new(agent::Orchestrator::new(
        pool.clone(),
        ollama.clone(),
        system_prompt,
        docker.clone(),
    ));

    // Spawn task processor
    let processor_orchestrator = orchestrator.clone();
    tokio::spawn(async move {
        while let Some(task_id) = task_rx.recv().await {
            info!("Processing task from queue: {}", task_id);
            if let Err(e) = processor_orchestrator.process_task(&task_id).await {
                error!("Failed to process task {}: {}", task_id, e);
            }
        }
    });

    // Create app state
    let state = AppState {
        pool,
        ollama,
        task_tx,
        docker,
    };

    // Create router
    let app = http::create_router(state);

    // Start server
    let addr = format!("{}:{}", config.server.host, config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    info!("Server listening on http://{}", addr);

    axum::serve(listener, app).await?;

    Ok(())
}
