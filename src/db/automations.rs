use super::schema::{Automation, CreateAutomation, UpdateAutomation};
use sqlx::SqlitePool;

pub async fn create_automation(
    pool: &SqlitePool,
    automation: CreateAutomation,
) -> anyhow::Result<Automation> {
    let required_inputs_json = automation
        .required_inputs
        .map(|v| serde_json::to_string(&v).unwrap());
    let container_image = automation
        .container_image
        .unwrap_or_else(|| "agent-lab/base:latest".to_string());

    sqlx::query(
        r#"
        INSERT INTO automations (id, name, description, system_prompt, required_inputs, container_image)
        VALUES (?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&automation.id)
    .bind(&automation.name)
    .bind(&automation.description)
    .bind(&automation.system_prompt)
    .bind(&required_inputs_json)
    .bind(&container_image)
    .execute(pool)
    .await?;

    get_automation(pool, &automation.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Failed to retrieve created automation"))
}

pub async fn get_automation(pool: &SqlitePool, id: &str) -> anyhow::Result<Option<Automation>> {
    let automation = sqlx::query_as::<_, Automation>("SELECT * FROM automations WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(automation)
}

pub async fn list_automations(pool: &SqlitePool) -> anyhow::Result<Vec<Automation>> {
    let automations =
        sqlx::query_as::<_, Automation>("SELECT * FROM automations ORDER BY name ASC")
            .fetch_all(pool)
            .await?;
    Ok(automations)
}

pub async fn update_automation(
    pool: &SqlitePool,
    id: &str,
    updates: UpdateAutomation,
) -> anyhow::Result<Option<Automation>> {
    let current = match get_automation(pool, id).await? {
        Some(a) => a,
        None => return Ok(None),
    };

    let name = updates.name.unwrap_or(current.name);
    let description = updates.description.or(current.description);
    let system_prompt = updates.system_prompt.unwrap_or(current.system_prompt);
    let required_inputs = updates
        .required_inputs
        .map(|v| serde_json::to_string(&v).unwrap())
        .or(current.required_inputs);
    let container_image = updates.container_image.unwrap_or(current.container_image);
    let now = chrono::Utc::now().to_rfc3339();

    sqlx::query(
        r#"
        UPDATE automations
        SET name = ?, description = ?, system_prompt = ?, required_inputs = ?, container_image = ?, updated_at = ?
        WHERE id = ?
        "#,
    )
    .bind(&name)
    .bind(&description)
    .bind(&system_prompt)
    .bind(&required_inputs)
    .bind(&container_image)
    .bind(&now)
    .bind(id)
    .execute(pool)
    .await?;

    get_automation(pool, id).await
}

pub async fn delete_automation(pool: &SqlitePool, id: &str) -> anyhow::Result<bool> {
    let result = sqlx::query("DELETE FROM automations WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(result.rows_affected() > 0)
}
