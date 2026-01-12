use crate::db::{self, Automation, ChainEntryType, CreateChainEntry, Task, TaskStatus};
use crate::docker::{ContainerManager, SpawnConfig, generate_mnemonic_id};
use crate::ollama::{ChatMessage, OllamaClient};
use anyhow::Result;
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::Arc;
use tracing::{error, info};

pub struct Orchestrator {
    pool: SqlitePool,
    ollama: OllamaClient,
    system_prompt: String,
    docker: Option<Arc<ContainerManager>>,
}

impl Orchestrator {
    pub fn new(
        pool: SqlitePool,
        ollama: OllamaClient,
        system_prompt: String,
        docker: Option<Arc<ContainerManager>>,
    ) -> Self {
        Self {
            pool,
            ollama,
            system_prompt,
            docker,
        }
    }

    pub async fn process_task(&self, task_id: &str) -> Result<()> {
        let task = db::get_task(&self.pool, task_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Task not found: {}", task_id))?;

        info!("Processing task: {} - {}", task.id, task.goal);

        // Mark task as running
        db::update_task_status(&self.pool, task_id, TaskStatus::Running).await?;

        // Build context for the orchestrator
        let context = self.build_context(&task).await?;

        // Run the agent
        match self.run_agent(&task, &context).await {
            Ok(_) => {
                info!("Task completed: {}", task_id);
            }
            Err(e) => {
                error!("Task failed: {} - {}", task_id, e);
                db::fail_task(&self.pool, task_id, &e.to_string()).await?;
            }
        }

        Ok(())
    }

    async fn build_context(&self, task: &Task) -> Result<String> {
        let automations = db::list_automations(&self.pool).await?;
        let running_tasks = db::get_running_tasks(&self.pool).await?;
        let pending_tasks = db::get_pending_tasks(&self.pool).await?;

        let automations_str = if automations.is_empty() {
            "No automations defined yet.".to_string()
        } else {
            automations
                .iter()
                .map(|a| {
                    format!(
                        "- {} ({}): {}",
                        a.name,
                        a.id,
                        a.description.as_deref().unwrap_or("No description")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        };

        let running_str = if running_tasks.is_empty() {
            "No running projects.".to_string()
        } else {
            running_tasks
                .iter()
                .map(|t| format!("- [{}] {}", t.id, t.goal))
                .collect::<Vec<_>>()
                .join("\n")
        };

        let pending_str = if pending_tasks.len() <= 1 {
            "No other pending tasks.".to_string()
        } else {
            pending_tasks
                .iter()
                .filter(|t| t.id != task.id)
                .map(|t| format!("- [{}] {}", t.id, t.goal))
                .collect::<Vec<_>>()
                .join("\n")
        };

        Ok(format!(
            r#"## Available Automations
{}

## Running Projects
{}

## Pending Tasks
{}

## Current Task
ID: {}
Goal: {}"#,
            automations_str, running_str, pending_str, task.id, task.goal
        ))
    }

    async fn run_agent(&self, task: &Task, context: &str) -> Result<()> {
        // Always spawn a container with Goose for task execution
        if let Some(ref docker) = self.docker {
            // Check if task has an explicit automation
            let automation = if let Some(ref automation_id) = task.automation_id {
                db::get_automation(&self.pool, automation_id)
                    .await?
                    .unwrap_or_else(|| {
                        // Fallback to code-project if specified automation not found
                        self.default_automation()
                    })
            } else {
                self.select_automation_for_goal(&task.goal)
                    .await
                    .unwrap_or_else(|_| self.default_automation())
            };

            info!("Spawning container with Goose for task: {}", task.goal);
            return self.spawn_with_automation(docker, task, &automation).await;
        }

        // Fallback to LLM only if Docker is not available
        info!("Docker not available - falling back to inline LLM");
        let full_prompt = self.system_prompt.replace("{{context}}", context);

        let messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: full_prompt,
                tool_calls: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: format!("Process this task: {}", task.goal),
                tool_calls: None,
            },
        ];

        info!("Sending request to LLM for task {}", task.id);

        // Simple single-turn completion (no tool calling for compatibility)
        let response = self.ollama.chat(messages, None).await?;

        // Log the thinking/response
        self.log_entry(
            &task.id,
            ChainEntryType::Think,
            serde_json::json!({ "response": &response.content }),
            Some(&response.content),
        )
        .await?;

        // Mark complete with the response
        db::complete_task(
            &self.pool,
            &task.id,
            serde_json::json!({ "response": response.content }),
        )
        .await?;

        self.log_entry(
            &task.id,
            ChainEntryType::Complete,
            serde_json::json!({ "summary": "Task completed" }),
            None,
        )
        .await?;

        Ok(())
    }

    /// Default automation when none is specified or found
    fn default_automation(&self) -> Automation {
        Automation {
            id: "code-project".to_string(),
            name: "Code Project".to_string(),
            description: Some("Default automation for general tasks".to_string()),
            system_prompt: "You are an autonomous agent. Complete the task thoroughly.".to_string(),
            required_inputs: None,
            container_image: "concierge-code:latest".to_string(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    /// Select the best automation for a given goal
    async fn select_automation_for_goal(&self, goal: &str) -> Result<Automation> {
        let goal_lower = goal.to_lowercase();

        // Match goal to automation type
        let automation_id = if goal_lower.contains("review") {
            "code-reviewer"
        } else if goal_lower.contains("script") {
            "script-writer"
        } else if goal_lower.contains("research") || goal_lower.contains("investigate") {
            "research-agent"
        } else {
            // Default to code-project for general coding tasks
            "code-project"
        };

        db::get_automation(&self.pool, automation_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("Automation '{}' not found", automation_id))
    }

    /// Spawn a container with a specific automation
    async fn spawn_with_automation(
        &self,
        docker: &Arc<ContainerManager>,
        task: &Task,
        automation: &Automation,
    ) -> Result<()> {
        let container_id = generate_mnemonic_id();

        // Register container in DB first
        db::create_container(
            &self.pool,
            &container_id,
            &task.id,
            &automation.container_image,
        )
        .await?;

        self.log_entry(
            &task.id,
            ChainEntryType::Spawn,
            serde_json::json!({
                "action": "spawn_container",
                "container_id": container_id,
                "automation": automation.name,
                "image": automation.container_image
            }),
            Some(&format!(
                "Spawning '{}' agent for task execution",
                automation.name
            )),
        )
        .await?;

        let config = SpawnConfig {
            task_id: task.id.clone(),
            image: automation.container_image.clone(),
            system_prompt: automation.system_prompt.clone(),
            goal: task.goal.clone(),
            env_vars: HashMap::new(),
        };

        docker
            .spawn_container_with_id(&container_id, config)
            .await?;

        info!(
            "Spawned container {} with automation '{}' for task {}",
            container_id, automation.name, task.id
        );

        // Don't mark as complete - the container will report back
        Ok(())
    }

    async fn log_entry(
        &self,
        task_id: &str,
        entry_type: ChainEntryType,
        content: serde_json::Value,
        reasoning: Option<&str>,
    ) -> Result<()> {
        db::append_chain_entry(
            &self.pool,
            CreateChainEntry {
                task_id: task_id.to_string(),
                parent_entry_id: None,
                actor: "orchestrator".to_string(),
                entry_type: entry_type.as_str().to_string(),
                content,
                reasoning: reasoning.map(|s| s.to_string()),
                metadata: None,
            },
        )
        .await?;
        Ok(())
    }
}
