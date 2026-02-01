mod handlers;

use crate::AppState;
use axum::{
    Router,
    routing::{delete, get, post, put},
};
use tower_http::{
    cors::{Any, CorsLayer},
    services::ServeDir,
    trace::TraceLayer,
};

pub fn create_router(state: AppState) -> Router {
    let api_routes = Router::new()
        // Tasks
        .route("/tasks", post(handlers::create_task))
        .route("/tasks", get(handlers::list_tasks))
        .route("/tasks/{id}", get(handlers::get_task))
        .route("/tasks/{id}", delete(handlers::cancel_task))
        .route("/tasks/{id}/chain", get(handlers::get_task_chain))
        .route("/tasks/{id}/chain/stream", get(handlers::stream_task_chain))
        .route("/tasks/{id}/revise", post(handlers::revise_task))
        // Automations
        .route("/automations", get(handlers::list_automations))
        .route("/automations", post(handlers::create_automation))
        .route("/automations/{id}", get(handlers::get_automation))
        .route("/automations/{id}", put(handlers::update_automation))
        .route("/automations/{id}", delete(handlers::delete_automation))
        // Chain
        .route("/chain/{id}", get(handlers::get_chain_entry))
        // Containers
        .route("/containers", get(handlers::list_containers))
        .route("/containers/spawn", post(handlers::spawn_container))
        .route("/containers/{id}", get(handlers::get_container))
        .route("/containers/{id}", delete(handlers::stop_container))
        .route("/containers/{id}/logs", get(handlers::get_container_logs))
        .route("/containers/{id}/report", post(handlers::container_report))
        .route("/containers/{id}/spawn", post(handlers::spawn_sub_agent))
        .route("/containers/{id}/shell", get(handlers::get_container_shell))
        // Container outputs (serve files created by agents)
        .route(
            "/outputs/{container_id}",
            get(handlers::list_container_outputs),
        )
        .route(
            "/outputs/{container_id}/{filename}",
            get(handlers::serve_container_output),
        )
        // System
        .route("/status", get(handlers::status));

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    Router::new()
        .nest("/api", api_routes)
        .fallback_service(ServeDir::new("web"))
        .layer(cors)
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}
