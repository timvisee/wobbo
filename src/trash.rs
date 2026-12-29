//! Deleted tasks, which can be restored for a while. See `tasks::restore`.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;

use crate::{
    App, activity,
    auth::User,
    db::{Conn, now},
    error::Result,
    tasks::{Deleted, KEEP_DELETED_MS, Task},
};

#[derive(Serialize)]
pub struct Trashed {
    id: String,
    deleted_at: i64,
    /// The task itself, followed by its subtasks.
    tasks: Vec<Task>,
}

/// What was deleted from the projects of the user, the latest first.
pub async fn list(State(app): State<App>, user: User) -> Result<Json<Vec<Trashed>>> {
    let rows: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT d.id, d.deleted_at, d.data FROM deleted_tasks d
         JOIN project_members m ON m.project_id = d.project_id AND m.user_id = $1
         WHERE d.deleted_at >= $2 ORDER BY d.deleted_at DESC, d.id LIMIT 500",
    )
    .bind(&user.id)
    .bind(now() - KEEP_DELETED_MS)
    .fetch_all(&app.db)
    .await?;
    let mut trash = Vec::with_capacity(rows.len());
    for (id, deleted_at, data) in rows {
        let Deleted { tasks, .. } =
            serde_json::from_str(&data).map_err(|error| anyhow::anyhow!(error))?;
        trash.push(Trashed {
            id,
            deleted_at,
            tasks,
        });
    }
    Ok(Json(trash))
}

/// Delete a task for good.
pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let deleted: Option<(String, String)> = sqlx::query_as(
        "DELETE FROM deleted_tasks WHERE id = $1 AND project_id IN
         (SELECT project_id FROM project_members WHERE user_id = $2) RETURNING project_id, data",
    )
    .bind(id)
    .bind(&user.id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((_, data)) = &deleted {
        forget(&mut tx, data).await?;
    }
    tx.commit().await?;
    if let Some((project_id, _)) = deleted {
        app.notify_project(&project_id).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Delete everything in the trash for good.
pub async fn empty(State(app): State<App>, user: User) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let deleted: Vec<(String, String)> = sqlx::query_as(
        "DELETE FROM deleted_tasks WHERE project_id IN
         (SELECT project_id FROM project_members WHERE user_id = $1) RETURNING project_id, data",
    )
    .bind(&user.id)
    .fetch_all(&mut *tx)
    .await?;
    for (_, data) in &deleted {
        forget(&mut tx, data).await?;
    }
    tx.commit().await?;
    let mut project_ids: Vec<_> = deleted.into_iter().map(|(id, _)| id).collect();
    project_ids.sort();
    project_ids.dedup();
    for project_id in project_ids {
        app.notify_project(&project_id).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// What is gone for good leaves nothing behind.
async fn forget(conn: &mut Conn, data: &str) -> Result<()> {
    // Without being able to read it there is nothing to go by.
    let Ok(Deleted { tasks, .. }) = serde_json::from_str(data) else {
        return Ok(());
    };
    for task in tasks {
        activity::forget(conn, &task.id).await?;
    }
    Ok(())
}
