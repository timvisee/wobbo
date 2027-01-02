//! Templates of projects and tasks, which are personal.
//!
//! Clients turn a template into tasks by themselves, so that it works offline.
//! The server stores templates, and adds what comes out of them all at once.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    App,
    auth::{User, clean_text},
    bulk::Bulk,
    db::{Conn, client_id, happened, id_taken, now},
    error::{Error, Result},
    look,
    projects::{self, CreateProject},
    tasks::{self, Task, TaskInput},
    waiting,
};

/// They are part of the state of the client, so keep them reasonable.
const MAX_BYTES: usize = 500_000;
const MAX_TOTAL_BYTES: i64 = 2_000_000;
const MAX_TASKS: usize = 2_000;
/// Size of the largest request to use one.
pub const MAX_USE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Serialize)]
pub struct Template {
    id: String,
    name: String,
    data: Value,
    updated_at: i64,
}

pub async fn load(conn: &mut Conn, user_id: &str) -> Result<Vec<Template>> {
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT id, name, data, updated_at FROM templates WHERE user_id = $1 ORDER BY name, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, data, updated_at)| Template {
            id,
            name,
            data: serde_json::from_str(&data).unwrap_or_default(),
            updated_at,
        })
        .collect())
}

#[derive(Deserialize)]
pub struct SaveTemplate {
    name: String,
    data: Value,
}

/// Create a template, or replace the one with this ID.
pub async fn save(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<SaveTemplate>,
) -> Result<StatusCode> {
    let id = client_id(Some(id))?;
    let name = clean_text(&input.name, "Name", 120)?;
    let tasks = input.data["tasks"].as_array().map(Vec::len);
    let Some(tasks) = tasks.filter(|_| input.data["version"].is_u64()) else {
        return Err(Error::bad("Invalid template"));
    };
    let data = input.data.to_string();
    if tasks > MAX_TASKS || data.len() > MAX_BYTES {
        return Err(Error::bad("This is too much for a template"));
    }
    let mut tx = app.write().await?;
    let used: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(SUM(LENGTH(data)), 0) AS BIGINT) FROM templates
         WHERE user_id = $1 AND id <> $2",
    )
    .bind(&user.id)
    .bind(&id)
    .fetch_one(&mut *tx)
    .await?;
    if used + data.len() as i64 > MAX_TOTAL_BYTES {
        return Err(Error::bad(
            "There is no room for more templates, delete one first",
        ));
    }
    let saved = sqlx::query(
        "INSERT INTO templates (id, user_id, name, data, updated_at) VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (id) DO UPDATE SET name = $3, data = $4, updated_at = $5
         WHERE templates.user_id = $2",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(name)
    .bind(data)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    if saved.rows_affected() == 0 {
        return Err(Error::not_found());
    }
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    sqlx::query("DELETE FROM templates WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Everything in a project, including completed tasks, to make a template of.
pub async fn source(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<Task>>> {
    let mut tx = app.db.begin().await?;
    projects::require_member(&mut tx, &user.id, &project_id).await?;
    Ok(Json(
        tasks::load_project(&mut tx, &user.id, &project_id).await?,
    ))
}

#[derive(Deserialize)]
pub struct Use {
    /// A project to create first, for everything to go in.
    project: Option<CreateProject>,
    /// Otherwise the one that exists.
    project_id: Option<String>,
    sections: Vec<NewSection>,
    /// All with an ID. Subtasks come after their parent.
    tasks: Vec<TaskInput>,
}

#[derive(Deserialize)]
struct NewSection {
    id: String,
    name: String,
}

/// Add sections and tasks to a project, or nothing if there is a problem.
pub async fn use_template(
    State(app): State<App>,
    user: User,
    Bulk(input, _turn): Bulk<Use>,
) -> Result<StatusCode> {
    if input.tasks.len() > MAX_TASKS || input.sections.len() > MAX_TASKS {
        return Err(Error::bad("This is too much to add at once"));
    }
    let mut tx = app.write().await?;
    let project_id = if let Some(project) = input.project {
        let id = client_id(project.id)?;
        if id_taken(&mut tx, "projects", &id).await? {
            // It arrived before.
            projects::require_member(&mut tx, &user.id, &id).await?;
            return Ok(StatusCode::NO_CONTENT);
        }
        app.require_room_for_project(&mut tx, &user.id).await?;
        let name = clean_text(&project.name, "Project name", 120)?;
        let color = projects::clean_color(&project.color)?;
        projects::insert(
            &mut tx,
            id.clone(),
            &user.id,
            &name,
            color,
            &project.layout,
            false,
        )
        .await?;
        look::copy(&mut tx, &id, project.look).await?;
        projects::set_editing(&mut tx, &id, project.editing).await?;
        id
    } else {
        let id = input.project_id.unwrap_or_default();
        projects::require_member(&mut tx, &user.id, &id).await?;
        id
    };
    for section in input.sections {
        let id = client_id(Some(section.id))?;
        if id_taken(&mut tx, "sections", &id).await? {
            return Ok(StatusCode::NO_CONTENT);
        }
        let name = clean_text(&section.name, "Section name", 120)?;
        projects::insert_section(&mut tx, id, &project_id, &name).await?;
    }
    app.require_room(&mut tx, &project_id, input.tasks.len())
        .await?;
    let mut position: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(position), 0) FROM tasks WHERE project_id = $1")
            .bind(&project_id)
            .fetch_one(&mut *tx)
            .await?;
    let mut waits = vec![];
    for mut fields in input.tasks {
        if fields.id.is_none() || fields.content.is_none() {
            return Err(Error::bad("Invalid task"));
        }
        let id = client_id(fields.id.take())?;
        // All of it arrived before, also when some was deleted since.
        if id_taken(&mut tx, "tasks", &id).await? || id_taken(&mut tx, "deleted_tasks", &id).await?
        {
            return Ok(StatusCode::NO_CONTENT);
        }
        // Once all of them are there.
        waits.extend(
            fields
                .waits_for
                .take()
                .flatten()
                .map(|other| (id.clone(), other)),
        );
        // The project is the same for all, and people can leave it any time.
        fields.project_id = None;
        if let Some(Some(assignee)) = &fields.assignee_id
            && projects::require_member(&mut tx, assignee, &project_id)
                .await
                .is_err()
        {
            fields.assignee_id = None;
        }
        fields.check_turns(&mut tx, &project_id).await?;
        // Sections that were there already can be gone by now.
        if let Some(Some(section)) = &fields.section_id {
            let found: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sections WHERE id = $1 AND project_id = $2",
            )
            .bind(section)
            .bind(&project_id)
            .fetch_one(&mut *tx)
            .await?;
            if found == 0 {
                fields.section_id = None;
            }
        }
        position += 1;
        let mut task = Task::new(id, project_id.clone(), &user.id);
        task.position = position;
        task.created_at = happened(fields.at);
        fields.apply(&mut tx, &user.id, &mut task).await?;
        if task.project_id != project_id {
            return Err(Error::bad("Invalid task"));
        }
        tasks::insert(&mut tx, &task).await?;
    }
    waiting::wait_again(&mut tx, Some(&user.id), &waits).await?;
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
