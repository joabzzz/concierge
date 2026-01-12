use super::schema::{ChainEntry, CreateChainEntry};
use sqlx::SqlitePool;
use uuid::Uuid;

pub async fn append_chain_entry(
    pool: &SqlitePool,
    entry: CreateChainEntry,
) -> anyhow::Result<ChainEntry> {
    let id = Uuid::new_v4().to_string();

    // Get next sequence number for this task
    let seq: (i64,) = sqlx::query_as(
        "SELECT COALESCE(MAX(sequence_num), -1) + 1 FROM chain_log WHERE task_id = ?",
    )
    .bind(&entry.task_id)
    .fetch_one(pool)
    .await?;

    let content_json = entry.content.to_string();
    let metadata_json = entry.metadata.map(|v| v.to_string());

    sqlx::query(
        r#"
        INSERT INTO chain_log (id, task_id, parent_entry_id, sequence_num, actor, entry_type, content, reasoning, metadata)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&id)
    .bind(&entry.task_id)
    .bind(&entry.parent_entry_id)
    .bind(seq.0)
    .bind(&entry.actor)
    .bind(&entry.entry_type)
    .bind(&content_json)
    .bind(&entry.reasoning)
    .bind(&metadata_json)
    .execute(pool)
    .await?;

    get_chain_entry(pool, &id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Failed to retrieve created chain entry"))
}

pub async fn get_chain_entry(pool: &SqlitePool, id: &str) -> anyhow::Result<Option<ChainEntry>> {
    let entry = sqlx::query_as::<_, ChainEntry>("SELECT * FROM chain_log WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(entry)
}

pub async fn get_task_chain(pool: &SqlitePool, task_id: &str) -> anyhow::Result<Vec<ChainEntry>> {
    let entries = sqlx::query_as::<_, ChainEntry>(
        "SELECT * FROM chain_log WHERE task_id = ? ORDER BY sequence_num ASC",
    )
    .bind(task_id)
    .fetch_all(pool)
    .await?;
    Ok(entries)
}
