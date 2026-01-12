use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Task {
    pub id: String,
    pub parent_id: Option<String>,
    pub goal: String,
    pub status: String,
    pub automation_id: Option<String>,
    pub inputs: Option<String>,
    pub result: Option<String>,
    pub error: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTask {
    pub goal: String,
    pub parent_id: Option<String>,
    pub automation_id: Option<String>,
    pub inputs: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Pending,
    Running,
    Completed,
    Failed,
    Cancelled,
}

impl TaskStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TaskStatus::Pending => "pending",
            TaskStatus::Running => "running",
            TaskStatus::Completed => "completed",
            TaskStatus::Failed => "failed",
            TaskStatus::Cancelled => "cancelled",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct ChainEntry {
    pub id: String,
    pub task_id: String,
    pub parent_entry_id: Option<String>,
    pub sequence_num: i64,
    pub timestamp: String,
    pub actor: String,
    pub entry_type: String,
    pub content: String,
    pub reasoning: Option<String>,
    pub state_snapshot_key: Option<String>,
    pub metadata: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateChainEntry {
    pub task_id: String,
    pub parent_entry_id: Option<String>,
    pub actor: String,
    pub entry_type: String,
    pub content: serde_json::Value,
    pub reasoning: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChainEntryType {
    Think,
    Execute,
    Spawn,
    Plan,
    Checkpoint,
    SubtaskComplete,
    Complete,
    Error,
}

impl ChainEntryType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ChainEntryType::Think => "think",
            ChainEntryType::Execute => "execute",
            ChainEntryType::Spawn => "spawn",
            ChainEntryType::Plan => "plan",
            ChainEntryType::Checkpoint => "checkpoint",
            ChainEntryType::SubtaskComplete => "subtask_complete",
            ChainEntryType::Complete => "complete",
            ChainEntryType::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Automation {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub system_prompt: String,
    pub required_inputs: Option<String>,
    pub container_image: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAutomation {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub system_prompt: String,
    pub required_inputs: Option<Vec<String>>,
    pub container_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateAutomation {
    pub name: Option<String>,
    pub description: Option<String>,
    pub system_prompt: Option<String>,
    pub required_inputs: Option<Vec<String>>,
    pub container_image: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct Container {
    pub id: String,
    pub task_id: String,
    pub docker_id: Option<String>,
    pub image: String,
    pub status: String,
    pub created_at: String,
    pub started_at: Option<String>,
    pub stopped_at: Option<String>,
    pub exit_code: Option<i32>,
}
