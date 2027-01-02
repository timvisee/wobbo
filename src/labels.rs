//! Settings of labels, and changing them everywhere at once.
//!
//! Colors and favorites are personal. Names are part of the tasks, so renaming
//! or deleting a label also changes the tasks in shared projects.

use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    auth::User,
    db::{Conn, Flag},
    error::Result,
    projects::clean_color,
    tasks::clean_label,
    walls,
};

#[derive(Serialize, sqlx::FromRow)]
pub struct Label {
    pub name: String,
    pub color: String,
    #[sqlx(try_from = "i64")]
    pub favorite: Flag,
}

pub async fn load(conn: &mut Conn, user_id: &str) -> Result<Vec<Label>> {
    Ok(
        sqlx::query_as("SELECT name, color, favorite FROM labels WHERE user_id = $1 ORDER BY name")
            .bind(user_id)
            .fetch_all(conn)
            .await?,
    )
}

/// Selects the tasks with label $1 that user $2 can change.
const TASKS: &str = "name = $1 AND task_id IN (SELECT t.id FROM tasks t
    JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $2)";

/// Take a label off all tasks, and forget its settings.
async fn remove(conn: &mut Conn, user_id: &str, name: &str) -> Result<()> {
    let sql = format!("DELETE FROM task_labels WHERE {TASKS}");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(name)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM labels WHERE name = $1 AND user_id = $2")
        .bind(name)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Someone else renamed a label. Its color and being a favorite move along, unless
/// the new one has those already.
async fn follow(conn: &mut Conn, user_id: &str, from: &str, to: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO labels (user_id, name, color, favorite)
         SELECT user_id, CAST($3 AS TEXT), color, favorite FROM labels
         WHERE user_id = $1 AND name = $2 ON CONFLICT DO NOTHING",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .execute(&mut *conn)
    .await?;
    // They can still have the old one on tasks that aren't shared.
    sqlx::query(
        "DELETE FROM labels WHERE user_id = $1 AND name = $2 AND NOT EXISTS (
             SELECT 1 FROM task_labels l JOIN tasks t ON t.id = l.task_id
             JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
             WHERE l.name = $2)",
    )
    .bind(user_id)
    .bind(from)
    .execute(conn)
    .await?;
    Ok(())
}

/// Let everyone who shares a project with the user load the changes.
async fn notify(app: &App, user_id: &str) -> Result<()> {
    let mut users: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT o.user_id FROM project_members m
         JOIN project_members o ON o.project_id = m.project_id WHERE m.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(&app.db)
    .await?;
    users.push(user_id.to_owned());
    app.hub.notify(users);
    Ok(())
}

#[derive(Deserialize)]
pub struct SaveLabel {
    pub name: String,
    /// What it is called now, to rename it. Joins labels when the new name
    /// exists already.
    pub previous: Option<String>,
    pub color: String,
    pub favorite: bool,
}

pub async fn insert(
    conn: &mut Conn,
    user_id: &str,
    name: &str,
    color: &str,
    favorite: bool,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO labels (user_id, name, color, favorite) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id, name) DO UPDATE SET color = $3, favorite = $4",
    )
    .bind(user_id)
    .bind(name)
    .bind(color)
    .bind(favorite as i64)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn save(
    State(app): State<App>,
    user: User,
    Json(input): Json<SaveLabel>,
) -> Result<StatusCode> {
    let name = clean_label(&input.name)?;
    let color = clean_color(&input.color)?;
    let mut tx = app.write().await?;
    if let Some(previous) = input.previous.filter(|previous| *previous != name) {
        walls::rename_label(&mut tx, &user.id, &previous, &name).await?;
        // Who else has these tasks, and chose a color for the label.
        let others: Vec<String> = sqlx::query_scalar(
            "SELECT s.user_id FROM labels s WHERE s.name = $1 AND s.user_id <> $2 AND EXISTS (
                 SELECT 1 FROM task_labels l JOIN tasks t ON t.id = l.task_id
                 JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $2
                 JOIN project_members o ON o.project_id = t.project_id AND o.user_id = s.user_id
                 WHERE l.name = $1)",
        )
        .bind(&previous)
        .bind(&user.id)
        .fetch_all(&mut *tx)
        .await?;
        let sql = format!(
            "INSERT INTO task_labels (task_id, name) SELECT task_id, CAST($3 AS TEXT)
             FROM task_labels WHERE {TASKS} ON CONFLICT DO NOTHING"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&previous)
            .bind(&user.id)
            .bind(&name)
            .execute(&mut *tx)
            .await?;
        remove(&mut tx, &user.id, &previous).await?;
        for other in others {
            follow(&mut tx, &other, &previous, &name).await?;
        }
    }
    insert(&mut tx, &user.id, &name, color, input.favorite).await?;
    tx.commit().await?;
    notify(&app, &user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct DeleteLabel {
    pub name: String,
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Json(input): Json<DeleteLabel>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    remove(&mut tx, &user.id, &input.name).await?;
    tx.commit().await?;
    notify(&app, &user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
