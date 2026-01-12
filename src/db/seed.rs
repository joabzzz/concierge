use super::automations::{create_automation, get_automation};
use super::schema::CreateAutomation;
use sqlx::SqlitePool;
use tracing::info;

/// Default automations to seed into the database
fn default_automations() -> Vec<CreateAutomation> {
    vec![
        CreateAutomation {
            id: "code-project".to_string(),
            name: "Code Project".to_string(),
            description: Some(
                "Full software development agent for implementing projects and features"
                    .to_string(),
            ),
            system_prompt: include_str!("../../prompts/automations/code-project.md").to_string(),
            required_inputs: None,
            container_image: Some("concierge-code:latest".to_string()),
        },
        CreateAutomation {
            id: "script-writer".to_string(),
            name: "Script Writer".to_string(),
            description: Some(
                "Specialist in writing utility scripts and automation tools".to_string(),
            ),
            system_prompt: include_str!("../../prompts/automations/script-writer.md").to_string(),
            required_inputs: None,
            container_image: Some("concierge-base:latest".to_string()),
        },
        CreateAutomation {
            id: "code-reviewer".to_string(),
            name: "Code Reviewer".to_string(),
            description: Some("Provides constructive code review feedback".to_string()),
            system_prompt: include_str!("../../prompts/automations/code-reviewer.md").to_string(),
            required_inputs: Some(vec!["code".to_string()]),
            container_image: Some("concierge-base:latest".to_string()),
        },
        CreateAutomation {
            id: "research-agent".to_string(),
            name: "Research Agent".to_string(),
            description: Some(
                "Investigates topics and synthesizes findings into reports".to_string(),
            ),
            system_prompt: include_str!("../../prompts/automations/research-agent.md").to_string(),
            required_inputs: None,
            container_image: Some("concierge-base:latest".to_string()),
        },
    ]
}

/// Seed default automations into the database (skips if already exist)
pub async fn seed_default_automations(pool: &SqlitePool) -> anyhow::Result<()> {
    for automation in default_automations() {
        // Check if already exists
        if get_automation(pool, &automation.id).await?.is_some() {
            continue;
        }

        info!("Seeding automation: {}", automation.name);
        create_automation(pool, automation).await?;
    }

    Ok(())
}
