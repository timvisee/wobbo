//! Statistics about completed tasks, and exporting everything.

use std::collections::HashSet;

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
    keys::Key,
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
    let data = gather(&app, &user, "Exported their data").await?;
    let headers = [(
        header::CONTENT_DISPOSITION,
        "attachment; filename=\"wobbo.json\"",
    )];
    Ok((headers, Json(data)))
}

/// The same for another Wobbo that imports it, with only what the key has access to.
pub async fn export_with_key(State(app): State<App>, key: Key) -> Result<Json<Value>> {
    app.require_open()?;
    key.require_read()?;
    let action = format!("Exported their data with the API key “{}”", key.name);
    let mut data = gather(&app, &key.user, &action).await?;
    // Only what an import uses, as keys can get in the hands of others.
    let mut user = json!({ "id": key.user.id, "name": key.user.name });
    if key.projects.is_none() {
        user["settings"] = data["user"]["settings"].take();
    }
    data["user"] = user;
    let keep = |list: &mut Value, id: &str| {
        if let Some(list) = list.as_array_mut() {
            list.retain(|item| item[id].as_str().is_some_and(|id| key.allows(id)));
        }
    };
    keep(&mut data["projects"], "id");
    keep(&mut data["sections"], "project_id");
    keep(&mut data["tasks"], "project_id");
    for name in ["members", "images"] {
        if let Some(all) = data[name].as_object_mut() {
            all.retain(|id, _| key.allows(id));
        }
    }
    for members in data["members"].as_object_mut().into_iter().flatten() {
        for member in members.1.as_array_mut().into_iter().flatten() {
            *member = json!({ "id": member["id"], "name": member["name"] });
        }
    }
    if key.projects.is_some() {
        let tasks = data["tasks"].as_array().into_iter().flatten();
        let tasks: Vec<&Value> = tasks.collect();
        let ids: HashSet<String> = tasks
            .iter()
            .filter_map(|task| Some(task["id"].as_str()?.to_owned()))
            .collect();
        let labels = tasks.iter().filter_map(|task| task["labels"].as_array());
        let labels: HashSet<String> = labels
            .flatten()
            .filter_map(|label| Some(label.as_str()?.to_owned()))
            .collect();
        let only = |list: &mut Value, name: &str, known: &HashSet<String>| {
            if let Some(list) = list.as_array_mut() {
                list.retain(|item| item[name].as_str().is_some_and(|id| known.contains(id)));
            }
        };
        only(&mut data["comments"], "task_id", &ids);
        only(&mut data["completions"], "task_id", &ids);
        only(&mut data["labels"], "name", &labels);
        data["templates"] = json!([]);
    }
    const USED: [&str; 10] = [
        "user",
        "projects",
        "sections",
        "members",
        "tasks",
        "comments",
        "completions",
        "images",
        "labels",
        "templates",
    ];
    if let Some(data) = data.as_object_mut() {
        data.retain(|name, _| USED.contains(&name.as_str()));
    }
    Ok(Json(data))
}

async fn gather(app: &App, user: &User, action: &str) -> Result<Value> {
    let mut data = json!(projects::everything(app, user.clone()).await?);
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
    audit::record(&mut tx, Area::Data, &user.id, action).await?;
    tx.commit().await?;
    Ok(data)
}
