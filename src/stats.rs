//! Statistics about completed tasks, and exporting everything.

use axum::{
    Json,
    extract::{Query, State},
    http::header,
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::User,
    db::{Conn, DAY_MS, now},
    error::Result,
    look, projects, tasks,
};

#[derive(Serialize, sqlx::FromRow)]
struct Completion {
    at: i64,
    project_id: Option<String>,
}

const YEAR: i64 = 400;

#[derive(Deserialize)]
pub struct Period {
    /// How far to look back, to not load a year for the count of today.
    days: Option<i64>,
}

/// What the user completed in the past year. The client counts these per day,
/// because it knows the timezone.
pub async fn stats(
    State(app): State<App>,
    user: User,
    Query(Period { days }): Query<Period>,
) -> Result<Json<Value>> {
    let recent: Vec<Completion> = sqlx::query_as(
        "SELECT completed_at AS at, project_id FROM completions
         WHERE user_id = $1 AND completed_at > $2 ORDER BY completed_at",
    )
    .bind(&user.id)
    .bind(now() - days.unwrap_or(YEAR).clamp(1, YEAR) * DAY_MS)
    .fetch_all(&app.db)
    .await?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM completions WHERE user_id = $1")
        .bind(&user.id)
        .fetch_one(&app.db)
        .await?;
    Ok(Json(json!({ "total": total, "recent": recent })))
}

/// When the user completed which tasks, as far as those still exist.
async fn load_completions(conn: &mut Conn, user_id: &str) -> Result<Vec<Value>> {
    let rows: Vec<(String, Option<String>, i64)> = sqlx::query_as(
        "SELECT c.task_id, c.due_date, c.completed_at FROM completions c
         JOIN tasks t ON t.id = c.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         WHERE c.user_id = $1 ORDER BY c.completed_at, c.id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let json =
        |(task_id, due_date, at)| json!({ "task_id": task_id, "due_date": due_date, "at": at });
    Ok(rows.into_iter().map(json).collect())
}

/// Everything the user has access to, as a file.
pub async fn export(State(app): State<App>, user: User) -> Result<impl IntoResponse> {
    let mut data = json!(projects::everything(&app, user.clone()).await?);
    // About this server rather than the user.
    if let Some(data) = data.as_object_mut() {
        data.remove("server");
        data.remove("unread");
    }
    let mut tx = app.db.begin().await?;
    data["tasks"] = json!(tasks::load_all(&mut tx, &user.id).await?);
    data["comments"] = json!(tasks::load_all_comments(&mut tx, &user.id).await?);
    data["completions"] = json!(load_completions(&mut tx, &user.id).await?);
    data["images"] = json!(look::images(&mut tx, &user.id).await?);
    audit::record(&mut tx, Area::Data, &user.id, "Exported their data").await?;
    tx.commit().await?;
    let headers = [(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"wobbo.json\"",
    )];
    Ok((headers, Json(data)))
}
