use super::schema::Container;
use sqlx::SqlitePool;

pub async fn create_container(
    pool: &SqlitePool,
    id: &str,
    task_id: &str,
    image: &str,
) -> anyhow::Result<Container> {
    sqlx::query(
        r#"
        INSERT INTO containers (id, task_id, image, status)
        VALUES (?, ?, ?, 'pending')
        "#,
    )
    .bind(id)
    .bind(task_id)
    .bind(image)
    .execute(pool)
    .await?;

    get_container(pool, id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("Failed to retrieve created container"))
}

pub async fn get_container(pool: &SqlitePool, id: &str) -> anyhow::Result<Option<Container>> {
    let container = sqlx::query_as::<_, Container>("SELECT * FROM containers WHERE id = ?")
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(container)
}
