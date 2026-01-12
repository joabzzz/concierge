use super::schema::{CreateTask, Task, TaskStatus};
use sqlx::SqlitePool;
use uuid::Uuid;

pub async fn create_task(pool: &SqlitePool, task: CreateTask) -> anyhow::Result<Task> {
    let id = Uuid::new_v4().to_string();
    let inputs_json = task.inputs.map(|v| v.to_string());

    sqlx::query(
        r#"
        INSERT INTO tasks (id, parent_id, goal, status, automation_id, inputs)
        VALUES (?, ?, ?, 'pending', ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&task.parent_id)
    .bind(&task.goal)
    .bind(&task.automation_id)
    .bind(&inputs_json)
    .execute(pool)
    .await?;

    get_task(pool, &id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Failed to retrieve created task"))
}

pub async fn get_task(pool: &SqlitePool, id: &str) -> anyhow::Result<Option<Task>> {
    let task = sqlx::query_as::<_, Task>("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(task)
}

pub async fn list_tasks(
    pool: &SqlitePool,
    status: Option<TaskStatus>,
) -> anyhow::Result<Vec<Task>> {
    let tasks = match status {
        Some(s) => {
            sqlx::query_as::<_, Task>(
                "SELECT * FROM tasks WHERE status = ? ORDER BY created_at DESC",
            )
            .bind(s.as_str())
            .fetch_all(pool)
            .await?
        }
        None => {
            sqlx::query_as::<_, Task>("SELECT * FROM tasks ORDER BY created_at DESC")
                .fetch_all(pool)
                .await?
        }
    };
    Ok(tasks)
}

pub async fn update_task_status(
    pool: &SqlitePool,
    id: &str,
    status: TaskStatus,
) -> anyhow::Result<()> {
    let now = chrono::Utc::now().to_rfc3339();

    match status {
        TaskStatus::Running => {
            sqlx::query("UPDATE tasks SET status = ?, started_at = ? WHERE id = ?")
                .bind(status.as_str())
                .bind(&now)
                .bind(id)
                .execute(pool)
                .await?;
        }
        TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled => {
            sqlx::query("UPDATE tasks SET status = ?, completed_at = ? WHERE id = ?")
                .bind(status.as_str())
                .bind(&now)
                .bind(id)
                .execute(pool)
                .await?;
        }
        TaskStatus::Pending => {
            sqlx::query("UPDATE tasks SET status = ? WHERE id = ?")
                .bind(status.as_str())
                .bind(id)
                .execute(pool)
                .await?;
        }
    }

    Ok(())
}

pub async fn complete_task(
    pool: &SqlitePool,
    id: &str,
    result: serde_json::Value,
) -> anyhow::Result<()> {
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query("UPDATE tasks SET status = 'completed', result = ?, completed_at = ? WHERE id = ?")
        .bind(result.to_string())
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn fail_task(pool: &SqlitePool, id: &str, error: &str) -> anyhow::Result<()> {
    let now = chrono::Utc::now().to_rfc3339();
    sqlx::query("UPDATE tasks SET status = 'failed', error = ?, completed_at = ? WHERE id = ?")
        .bind(error)
        .bind(&now)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn get_pending_tasks(pool: &SqlitePool) -> anyhow::Result<Vec<Task>> {
    list_tasks(pool, Some(TaskStatus::Pending)).await
}

pub async fn get_running_tasks(pool: &SqlitePool) -> anyhow::Result<Vec<Task>> {
    list_tasks(pool, Some(TaskStatus::Running)).await
}
