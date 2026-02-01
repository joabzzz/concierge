use crate::AppState;
use crate::db::{
    self, CreateAutomation, CreateChainEntry, CreateTask, TaskStatus, UpdateAutomation,
};
use crate::docker::SpawnConfig;
use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use futures::stream;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use tokio_util::io::ReaderStream;

#[derive(Debug, Serialize)]
pub struct ApiError {
    pub error: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        (StatusCode::INTERNAL_SERVER_ERROR, Json(self)).into_response()
    }
}

impl From<anyhow::Error> for ApiError {
    fn from(err: anyhow::Error) -> Self {
        ApiError {
            error: err.to_string(),
        }
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;

// Task handlers

#[derive(Debug, Deserialize)]
pub struct CreateTaskRequest {
    pub goal: String,
    pub parent_id: Option<String>,
    pub automation_id: Option<String>,
    pub inputs: Option<serde_json::Value>,
}

pub async fn create_task(
    State(state): State<AppState>,
    Json(req): Json<CreateTaskRequest>,
) -> ApiResult<db::Task> {
    let task = db::create_task(
        &state.pool,
        CreateTask {
            goal: req.goal,
            parent_id: req.parent_id,
            automation_id: req.automation_id,
            inputs: req.inputs,
        },
    )
    .await?;

    // Queue task for processing
    state.task_tx.send(task.id.clone()).await.ok();

    Ok(Json(task))
}

#[derive(Debug, Deserialize)]
pub struct ListTasksQuery {
    pub status: Option<String>,
}

pub async fn list_tasks(
    State(state): State<AppState>,
    Query(query): Query<ListTasksQuery>,
) -> ApiResult<Vec<db::Task>> {
    let status = query.status.and_then(|s| match s.as_str() {
        "pending" => Some(TaskStatus::Pending),
        "running" => Some(TaskStatus::Running),
        "completed" => Some(TaskStatus::Completed),
        "failed" => Some(TaskStatus::Failed),
        "cancelled" => Some(TaskStatus::Cancelled),
        _ => None,
    });
    let tasks = db::list_tasks(&state.pool, status).await?;
    Ok(Json(tasks))
}

pub async fn get_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<db::Task>, (StatusCode, Json<ApiError>)> {
    match db::get_task(&state.pool, &id).await {
        Ok(Some(task)) => Ok(Json(task)),
        Ok(None) => Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "Task not found".to_string(),
            }),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

pub async fn cancel_task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<()>, ApiError> {
    db::update_task_status(&state.pool, &id, TaskStatus::Cancelled).await?;
    Ok(Json(()))
}

pub async fn get_task_chain(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> ApiResult<Vec<db::ChainEntry>> {
    let chain = db::get_task_chain(&state.pool, &id).await?;
    Ok(Json(chain))
}

/// SSE endpoint: streams new chain entries for a task in real-time
pub async fn stream_task_chain(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    struct SseState {
        pool: sqlx::SqlitePool,
        task_id: String,
        last_seq: i64,
        done: bool,
    }

    let initial = SseState {
        pool: state.pool.clone(),
        task_id: id,
        last_seq: -1,
        done: false,
    };

    let event_stream = stream::unfold(initial, |mut state| async move {
        if state.done {
            return None;
        }

        tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

        let mut data = String::new();

        // Query for new entries since last_seq
        if let Ok(entries) = sqlx::query_as::<_, db::ChainEntry>(
            "SELECT * FROM chain_log WHERE task_id = ? AND sequence_num > ? ORDER BY sequence_num ASC",
        )
        .bind(&state.task_id)
        .bind(state.last_seq)
        .fetch_all(&state.pool)
        .await
        {
            for entry in &entries {
                state.last_seq = entry.sequence_num;
                if let Ok(json) = serde_json::to_string(&entry) {
                    data.push_str(&format!("data: {}\n\n", json));
                }
            }
        }

        // Check if task is terminal
        if let Ok(Some(task)) = db::get_task(&state.pool, &state.task_id).await {
            let status = task.status.as_str();
            if status == "completed" || status == "failed" || status == "cancelled" {
                data.push_str("data: {\"done\":true}\n\n");
                state.done = true;
            }
        }

        if data.is_empty() {
            data.push_str(": keepalive\n\n");
        }

        Some((Ok::<_, std::convert::Infallible>(data), state))
    });

    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream")
        .header(header::CACHE_CONTROL, "no-cache")
        .header("X-Accel-Buffering", "no")
        .body(Body::from_stream(event_stream))
        .unwrap()
}

// Chain handlers

pub async fn get_chain_entry(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<db::ChainEntry>, (StatusCode, Json<ApiError>)> {
    match db::get_chain_entry(&state.pool, &id).await {
        Ok(Some(entry)) => Ok(Json(entry)),
        Ok(None) => Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "Chain entry not found".to_string(),
            }),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

// Automation handlers

pub async fn list_automations(State(state): State<AppState>) -> ApiResult<Vec<db::Automation>> {
    let automations = db::list_automations(&state.pool).await?;
    Ok(Json(automations))
}

#[derive(Debug, Deserialize)]
pub struct CreateAutomationRequest {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub system_prompt: String,
    pub required_inputs: Option<Vec<String>>,
    pub container_image: Option<String>,
}

pub async fn create_automation(
    State(state): State<AppState>,
    Json(req): Json<CreateAutomationRequest>,
) -> ApiResult<db::Automation> {
    let automation = db::create_automation(
        &state.pool,
        CreateAutomation {
            id: req.id,
            name: req.name,
            description: req.description,
            system_prompt: req.system_prompt,
            required_inputs: req.required_inputs,
            container_image: req.container_image,
        },
    )
    .await?;
    Ok(Json(automation))
}

pub async fn get_automation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<db::Automation>, (StatusCode, Json<ApiError>)> {
    match db::get_automation(&state.pool, &id).await {
        Ok(Some(automation)) => Ok(Json(automation)),
        Ok(None) => Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "Automation not found".to_string(),
            }),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

#[derive(Debug, Deserialize)]
pub struct UpdateAutomationRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub system_prompt: Option<String>,
    pub required_inputs: Option<Vec<String>>,
    pub container_image: Option<String>,
}

pub async fn update_automation(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<UpdateAutomationRequest>,
) -> Result<Json<db::Automation>, (StatusCode, Json<ApiError>)> {
    match db::update_automation(
        &state.pool,
        &id,
        UpdateAutomation {
            name: req.name,
            description: req.description,
            system_prompt: req.system_prompt,
            required_inputs: req.required_inputs,
            container_image: req.container_image,
        },
    )
    .await
    {
        Ok(Some(automation)) => Ok(Json(automation)),
        Ok(None) => Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "Automation not found".to_string(),
            }),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

pub async fn delete_automation(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<()>, (StatusCode, Json<ApiError>)> {
    match db::delete_automation(&state.pool, &id).await {
        Ok(true) => Ok(Json(())),
        Ok(false) => Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "Automation not found".to_string(),
            }),
        )),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

// Container handlers

#[derive(Debug, Deserialize)]
pub struct SpawnContainerRequest {
    pub task_id: String,
    pub image: Option<String>,
    pub goal: String,
    pub system_prompt: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SpawnContainerResponse {
    pub container_id: String,
}

pub async fn spawn_container(
    State(state): State<AppState>,
    Json(req): Json<SpawnContainerRequest>,
) -> Result<Json<SpawnContainerResponse>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    let image = req
        .image
        .unwrap_or_else(|| "concierge-base:latest".to_string());
    let system_prompt = req.system_prompt.unwrap_or_else(|| {
        "You are a helpful assistant running in a container. Complete the given goal.".to_string()
    });

    let config = SpawnConfig {
        task_id: req.task_id.clone(),
        image,
        system_prompt,
        goal: req.goal,
        env_vars: HashMap::new(),
    };

    // Generate container ID first so we can register before spawning
    let container_id = uuid::Uuid::new_v4().to_string();

    // Register in DB first so container can report progress
    db::create_container(&state.pool, &container_id, &req.task_id, &config.image)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: format!("Failed to register container: {}", e),
                }),
            )
        })?;

    // Spawn container with pre-generated ID
    match docker.spawn_container_with_id(&container_id, config).await {
        Ok(_) => {}
        Err(e) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: format!("Failed to spawn container: {}", e),
                }),
            ));
        }
    };

    Ok(Json(SpawnContainerResponse { container_id }))
}

#[derive(Debug, Serialize)]
pub struct EnrichedContainerInfo {
    pub id: String,
    pub name: String,
    pub image: String,
    pub status: String,
    pub created: i64,
    pub task_id: Option<String>,
    pub title: Option<String>,
    pub goal: Option<String>,
    pub port: Option<u16>,
    pub task_status: Option<String>, // "pending", "running", "completed", "failed"
}

/// Generate a short title from the goal (e.g., "2048 Game" or "Finance App")
fn generate_short_title(goal: &str) -> String {
    let goal_lower = goal.to_lowercase();

    // Try to extract key project type
    if goal_lower.contains("2048") {
        return "2048".to_string();
    }
    if goal_lower.contains("finance") || goal_lower.contains("budget") {
        return "Finance".to_string();
    }
    if goal_lower.contains("dashboard") {
        return "Dashboard".to_string();
    }
    if goal_lower.contains("todo") || goal_lower.contains("task") {
        return "Todo".to_string();
    }
    if goal_lower.contains("chat") {
        return "Chat".to_string();
    }
    if goal_lower.contains("game") {
        return "Game".to_string();
    }
    if goal_lower.contains("api") {
        return "API".to_string();
    }
    if goal_lower.contains("blog") {
        return "Blog".to_string();
    }

    // Fallback: take first significant word after "create/build/make"
    let words: Vec<&str> = goal.split_whitespace().collect();
    let skip_words = [
        "create",
        "build",
        "make",
        "write",
        "implement",
        "develop",
        "a",
        "an",
        "the",
    ];

    for word in &words {
        let w = word.to_lowercase();
        let clean = w.trim_matches(|c: char| !c.is_alphanumeric());
        if !skip_words.contains(&clean) && clean.len() > 2 {
            // Capitalize first letter
            let mut chars: Vec<char> = clean.chars().collect();
            if let Some(first) = chars.first_mut() {
                *first = first.to_uppercase().next().unwrap_or(*first);
            }
            let title: String = chars.into_iter().take(9).collect();
            return title;
        }
    }

    "Project".to_string()
}

pub async fn list_containers(
    State(state): State<AppState>,
) -> Result<Json<Vec<EnrichedContainerInfo>>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    let containers = docker.list_containers().await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )
    })?;

    // Enrich containers with task info from database
    let mut enriched = Vec::new();
    for c in containers {
        let mut title = None;
        let mut task_id = None;
        let mut goal = None;
        let mut task_status = None;

        // Look up container in DB to get task_id
        if let Ok(Some(db_container)) =
            sqlx::query_as::<_, db::Container>("SELECT * FROM containers WHERE id = ?")
                .bind(&c.id)
                .fetch_optional(&state.pool)
                .await
        {
            task_id = Some(db_container.task_id.clone());

            // Get the task to get the goal and status
            if let Ok(Some(task)) = db::get_task(&state.pool, &db_container.task_id).await {
                title = Some(generate_short_title(&task.goal));
                goal = Some(task.goal);
                task_status = Some(format!("{:?}", task.status).to_lowercase());
            }
        }

        enriched.push(EnrichedContainerInfo {
            id: c.id,
            name: c.name,
            image: c.image,
            status: c.status,
            created: c.created,
            task_id,
            title,
            goal,
            port: c.port,
            task_status,
        });
    }

    Ok(Json(enriched))
}

#[derive(Debug, Serialize)]
pub struct ContainerResponse {
    pub id: String,
    pub logs: Vec<String>,
}

pub async fn get_container(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ContainerResponse>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    match docker.get_logs(&id, 100).await {
        Ok(logs) => Ok(Json(ContainerResponse { id, logs })),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

pub async fn stop_container(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<()>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    match docker.stop_container(&id).await {
        Ok(()) => Ok(Json(())),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

#[derive(Debug, Deserialize)]
pub struct GetLogsQuery {
    pub tail: Option<usize>,
}

pub async fn get_container_logs(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<GetLogsQuery>,
) -> Result<Json<Vec<String>>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    let tail = query.tail.unwrap_or(100);
    match docker.get_logs(&id, tail).await {
        Ok(logs) => Ok(Json(logs)),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )),
    }
}

#[derive(Debug, Deserialize)]
pub struct ContainerReportRequest {
    pub entry_type: String,
    pub content: serde_json::Value,
    pub reasoning: Option<String>,
}

pub async fn container_report(
    State(state): State<AppState>,
    Path(container_id): Path<String>,
    Json(req): Json<ContainerReportRequest>,
) -> Result<Json<()>, (StatusCode, Json<ApiError>)> {
    // Get task_id from database containers table (don't require Docker container to exist)
    let db_container: Option<db::Container> =
        sqlx::query_as("SELECT * FROM containers WHERE id = ?")
            .bind(&container_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiError {
                        error: e.to_string(),
                    }),
                )
            })?;

    let task_id = match db_container {
        Some(c) => c.task_id,
        None => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(ApiError {
                    error: "Container not registered in database".to_string(),
                }),
            ));
        }
    };

    // Log to chain
    db::append_chain_entry(
        &state.pool,
        CreateChainEntry {
            task_id: task_id.clone(),
            parent_entry_id: None,
            actor: container_id,
            entry_type: req.entry_type.clone(),
            content: req.content,
            reasoning: req.reasoning,
            metadata: None,
        },
    )
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )
    })?;

    // If complete/error, update task status
    if req.entry_type == "complete" {
        db::update_task_status(&state.pool, &task_id, TaskStatus::Completed)
            .await
            .ok();
    } else if req.entry_type == "error" {
        db::update_task_status(&state.pool, &task_id, TaskStatus::Failed)
            .await
            .ok();
    }

    Ok(Json(()))
}

// Sub-agent spawning (container spawning a child container)

#[derive(Debug, Deserialize)]
pub struct SpawnSubAgentRequest {
    pub goal: String,
    pub automation_id: Option<String>,
    pub system_prompt: Option<String>,
}

pub async fn spawn_sub_agent(
    State(state): State<AppState>,
    Path(parent_container_id): Path<String>,
    Json(req): Json<SpawnSubAgentRequest>,
) -> Result<Json<SpawnContainerResponse>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    // Get parent container's task_id from DB
    let parent_container: Option<db::Container> =
        sqlx::query_as("SELECT * FROM containers WHERE id = ?")
            .bind(&parent_container_id)
            .fetch_optional(&state.pool)
            .await
            .map_err(|e| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ApiError {
                        error: e.to_string(),
                    }),
                )
            })?;

    let parent_task_id = match parent_container {
        Some(c) => c.task_id,
        None => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(ApiError {
                    error: "Parent container not found".to_string(),
                }),
            ));
        }
    };

    // Determine automation config
    let (image, system_prompt) = if let Some(automation_id) = &req.automation_id {
        match db::get_automation(&state.pool, automation_id).await {
            Ok(Some(a)) => (a.container_image, a.system_prompt),
            _ => (
                "concierge-base:latest".to_string(),
                req.system_prompt
                    .unwrap_or_else(|| "You are a helpful sub-agent.".to_string()),
            ),
        }
    } else {
        (
            "concierge-base:latest".to_string(),
            req.system_prompt
                .unwrap_or_else(|| "You are a helpful sub-agent.".to_string()),
        )
    };

    // Create child task
    let child_task = db::create_task(
        &state.pool,
        CreateTask {
            goal: req.goal.clone(),
            parent_id: Some(parent_task_id.clone()),
            automation_id: req.automation_id,
            inputs: None,
        },
    )
    .await
    .map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: format!("Failed to create child task: {}", e),
            }),
        )
    })?;

    // Update task to running
    db::update_task_status(&state.pool, &child_task.id, TaskStatus::Running)
        .await
        .ok();

    // Generate container ID and register
    let container_id = uuid::Uuid::new_v4().to_string();
    db::create_container(&state.pool, &container_id, &child_task.id, &image)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: format!("Failed to register container: {}", e),
                }),
            )
        })?;

    // Log spawn action
    db::append_chain_entry(
        &state.pool,
        CreateChainEntry {
            task_id: parent_task_id.clone(),
            parent_entry_id: None,
            actor: parent_container_id,
            entry_type: "spawn".to_string(),
            content: serde_json::json!({
                "action": "spawn_sub_agent",
                "child_task_id": child_task.id,
                "child_container_id": container_id,
                "goal": req.goal
            }),
            reasoning: Some("Spawning sub-agent for subtask".to_string()),
            metadata: None,
        },
    )
    .await
    .ok();

    // Spawn the container
    let config = SpawnConfig {
        task_id: child_task.id,
        image,
        system_prompt,
        goal: req.goal,
        env_vars: HashMap::new(),
    };

    docker
        .spawn_container_with_id(&container_id, config)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: format!("Failed to spawn container: {}", e),
                }),
            )
        })?;

    Ok(Json(SpawnContainerResponse { container_id }))
}

// Shell access for containers

#[derive(Debug, Serialize)]
pub struct ShellInfoResponse {
    pub container_id: String,
    pub docker_name: String,
    pub shell_command: String,
    pub status: String,
}

pub async fn get_container_shell(
    State(state): State<AppState>,
    Path(container_id): Path<String>,
) -> Result<Json<ShellInfoResponse>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    // Get container info to check if running
    let containers = docker.list_containers().await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: e.to_string(),
            }),
        )
    })?;

    let container = containers.iter().find(|c| c.id == container_id);

    let (status, docker_name) = match container {
        Some(c) => (c.status.clone(), c.name.clone()),
        None => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(ApiError {
                    error: "Container not found or not running".to_string(),
                }),
            ));
        }
    };

    let is_running = status.to_lowercase().contains("up");
    if !is_running {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                error: "Container is not running".to_string(),
            }),
        ));
    }

    // Build shell command - remove leading slash from docker name
    let clean_name = docker_name.trim_start_matches('/');
    let shell_command = format!("docker exec -it {} /bin/bash", clean_name);

    Ok(Json(ShellInfoResponse {
        container_id,
        docker_name: clean_name.to_string(),
        shell_command,
        status,
    }))
}

// System handlers

#[derive(Debug, Serialize)]
pub struct StatusResponse {
    pub status: String,
    pub version: String,
    pub docker: bool,
}

pub async fn status(State(state): State<AppState>) -> Json<StatusResponse> {
    Json(StatusResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        docker: state.docker.is_some(),
    })
}

// Output file serving

#[derive(Debug, Serialize)]
pub struct OutputFile {
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Serialize)]
pub struct OutputsListResponse {
    pub container_id: String,
    pub files: Vec<OutputFile>,
}

/// List files in a container's output directory
pub async fn list_container_outputs(
    Path(container_id): Path<String>,
) -> Result<Json<OutputsListResponse>, (StatusCode, Json<ApiError>)> {
    let output_dir = get_output_dir(&container_id);

    if !output_dir.exists() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "Output directory not found".to_string(),
            }),
        ));
    }

    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&output_dir) {
        for entry in entries.flatten() {
            if let Ok(metadata) = entry.metadata()
                && metadata.is_file()
            {
                files.push(OutputFile {
                    name: entry.file_name().to_string_lossy().to_string(),
                    size: metadata.len(),
                });
            }
        }
    }

    Ok(Json(OutputsListResponse {
        container_id,
        files,
    }))
}

/// Serve a specific file from container outputs
pub async fn serve_container_output(
    Path((container_id, filename)): Path<(String, String)>,
) -> Result<Response, (StatusCode, Json<ApiError>)> {
    // Security: prevent path traversal
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiError {
                error: "Invalid filename".to_string(),
            }),
        ));
    }

    let output_dir = get_output_dir(&container_id);
    let file_path = output_dir.join(&filename);

    if !file_path.exists() || !file_path.is_file() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiError {
                error: "File not found".to_string(),
            }),
        ));
    }

    // Determine content type based on extension
    let content_type = match file_path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html",
        Some("css") => "text/css",
        Some("js") => "application/javascript",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("txt") => "text/plain",
        Some("md") => "text/markdown",
        _ => "application/octet-stream",
    };

    let file = tokio::fs::File::open(&file_path).await.map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError {
                error: format!("Failed to open file: {}", e),
            }),
        )
    })?;

    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);

    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .body(body)
        .unwrap())
}

fn get_output_dir(container_id: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(format!("{}/concierge/outputs/{}", home, container_id))
}

// Revision/feedback for completed tasks

#[derive(Debug, Deserialize)]
pub struct ReviseTaskRequest {
    pub feedback: String,
}

#[derive(Debug, Serialize)]
pub struct ReviseTaskResponse {
    pub task_id: String,
    pub container_id: String,
}

/// Send feedback to revise a completed task - spawns a new container with the feedback
pub async fn revise_task(
    State(state): State<AppState>,
    Path(task_id): Path<String>,
    Json(req): Json<ReviseTaskRequest>,
) -> Result<Json<ReviseTaskResponse>, (StatusCode, Json<ApiError>)> {
    let docker = state.docker.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(ApiError {
                error: "Docker not available".to_string(),
            }),
        )
    })?;

    // Get the original task
    let task = db::get_task(&state.pool, &task_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: e.to_string(),
                }),
            )
        })?
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ApiError {
                    error: "Task not found".to_string(),
                }),
            )
        })?;

    // Find the original container ID from the chain
    let chain = db::get_task_chain(&state.pool, &task_id)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: e.to_string(),
                }),
            )
        })?;

    let container_id = chain
        .iter()
        .find(|e| e.entry_type == "spawn")
        .and_then(|e| serde_json::from_str::<serde_json::Value>(&e.content).ok())
        .and_then(|v| {
            v.get("container_id")
                .and_then(|c| c.as_str().map(|s| s.to_string()))
        })
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(ApiError {
                    error: "No container found for this task".to_string(),
                }),
            )
        })?;

    // Stop and remove any existing container with this ID first
    // This is important because the container may still be running (serving HTTP)
    if let Err(e) = docker.stop_container(&container_id).await {
        tracing::warn!("Failed to stop container {}: {}", container_id, e);
    }

    // Small delay to ensure Docker has time to stop the container
    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

    // Force remove the container (handles both stopped and running states)
    if let Err(e) = docker.remove_container(&container_id).await {
        tracing::warn!("Failed to remove container {}: {}", container_id, e);
    }

    // Update task status back to running
    db::update_task_status(&state.pool, &task_id, TaskStatus::Running)
        .await
        .ok();

    // Log the revision
    db::append_chain_entry(
        &state.pool,
        CreateChainEntry {
            task_id: task_id.clone(),
            parent_entry_id: None,
            actor: "user".to_string(),
            entry_type: "revise".to_string(),
            content: serde_json::json!({
                "feedback": req.feedback,
                "container_id": container_id,
            }),
            reasoning: Some("User requested revision".to_string()),
            metadata: None,
        },
    )
    .await
    .ok();

    // Build the revision prompt
    let revision_goal = format!(
        "REVISION REQUEST for previous task.\n\n\
        ORIGINAL GOAL: {}\n\n\
        USER FEEDBACK: {}\n\n\
        The previous work is already in /workspace/output/. Review the existing files and apply the requested changes.",
        task.goal, req.feedback
    );

    let config = SpawnConfig {
        task_id: task_id.clone(),
        image: "concierge-code:latest".to_string(),
        system_prompt: "You are revising existing work based on user feedback.".to_string(),
        goal: revision_goal,
        env_vars: std::collections::HashMap::new(),
    };

    docker
        .spawn_container_with_id(&container_id, config)
        .await
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ApiError {
                    error: format!("Failed to spawn container: {}", e),
                }),
            )
        })?;

    Ok(Json(ReviseTaskResponse {
        task_id,
        container_id,
    }))
}
