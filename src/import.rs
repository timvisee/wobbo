//! Adds many projects and tasks at once. Clients read the files of other apps
//! and send what they found, see `web/src/lib/import.ts`.

use std::collections::HashMap;

use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{User, clean_text},
    db::{client_id, happened_ever, id_taken, new_id, now},
    error::{Error, Result},
    look, projects,
    tasks::{self, Task, TaskInput},
    waiting,
};

/// Size of the largest import, in bytes and tasks.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_TASKS: usize = 20_000;
/// Projects and sections, which are few unless someone wants to cause trouble.
const MAX_PLACES: usize = 10_000;
const MAX_COMMENTS: usize = 50_000;
/// Times that something was completed. Enough for years of daily tasks.
const MAX_DONE: usize = 100_000;

#[derive(Deserialize)]
pub struct Import {
    projects: Vec<ImportProject>,
}

#[derive(Deserialize)]
struct ImportProject {
    /// Chosen by the client, to recognize an import that is sent again.
    id: String,
    /// Tells what it is, to recognize when someone imports the same again.
    key: Option<String>,
    /// Put the tasks in the inbox rather than in a new project.
    inbox: bool,
    name: String,
    color: String,
    layout: String,
    look: Option<look::Look>,
    /// The picture that is part of the look, as base64.
    image: Option<String>,
    archived: bool,
    #[serde(default)]
    favorite: bool,
    view: Option<serde_json::Map<String, Value>>,
    sections: Vec<String>,
    /// Subtasks come after their parent.
    tasks: Vec<ImportTask>,
}

#[derive(Deserialize)]
struct ImportTask {
    /// Has no references to other things, these are positions in the lists.
    task: TaskInput,
    section: Option<usize>,
    parent: Option<usize>,
    /// The task that it waits for, which may be further on.
    waits_for: Option<usize>,
    completed_at: Option<i64>,
    /// Every time that the user completed it. When left out, that is once for a
    /// completed task.
    done: Option<Vec<ImportDone>>,
    /// The user has to do it. Others may not exist here.
    #[serde(default)]
    mine: bool,
    /// Who added it through a guest link.
    guest_name: Option<String>,
    comments: Vec<ImportComment>,
}

#[derive(Deserialize)]
struct ImportDone {
    at: i64,
    due_date: Option<String>,
}

#[derive(Deserialize)]
struct ImportComment {
    content: String,
    at: Option<i64>,
}

#[derive(Deserialize)]
pub struct Known {
    keys: Vec<String>,
}

/// Which of these the user imported before, and still has. With when that was.
pub async fn known(
    State(app): State<App>,
    user: User,
    Json(input): Json<Known>,
) -> Result<Json<HashMap<String, i64>>> {
    let known: Vec<(String, i64)> =
        sqlx::query_as("SELECT key, MAX(at) FROM imports WHERE user_id = $1 GROUP BY key")
            .bind(&user.id)
            .fetch_all(&app.db)
            .await?;
    let known = known
        .into_iter()
        .filter(|(key, _)| input.keys.contains(key));
    Ok(Json(known.collect()))
}

/// Import everything, or nothing if there is a problem.
pub async fn import(
    State(app): State<App>,
    user: User,
    Json(input): Json<Import>,
) -> Result<Json<Value>> {
    let count: usize = input.projects.iter().map(|p| p.tasks.len()).sum();
    let places: usize = input.projects.iter().map(|p| p.sections.len() + 1).sum();
    let tasks = || input.projects.iter().flat_map(|p| &p.tasks);
    let comments: usize = tasks().map(|task| task.comments.len()).sum();
    let done: usize = tasks().flat_map(|task| &task.done).map(Vec::len).sum();
    if count > MAX_TASKS || places > MAX_PLACES || comments > MAX_COMMENTS || done > MAX_DONE {
        return Err(Error::bad("This is too much to import at once"));
    }
    let mut tx = app.write().await?;
    for project in input.projects {
        // Becomes the ID of the project, or of the first task for the inbox.
        let import_id = client_id(Some(project.id))?;
        let project_id = if project.inbox {
            projects::inbox_id(&mut tx, &user.id).await?
        } else {
            if id_taken(&mut tx, "projects", &import_id).await? {
                continue;
            }
            app.require_room_for_project(&mut tx, &user.id).await?;
            let name = clean_text(&project.name, "Project name", 120)?;
            let color = projects::clean_color(&project.color)?;
            projects::insert(
                &mut tx,
                import_id.clone(),
                &user.id,
                &name,
                color,
                &project.layout,
                false,
            )
            .await?;
            look::restore(&mut tx, &import_id, project.look, project.image).await?;
            sqlx::query("UPDATE projects SET archived = $1 WHERE id = $2")
                .bind(project.archived as i64)
                .bind(&import_id)
                .execute(&mut *tx)
                .await?;
            let view = project.view.map(|view| Value::Object(view).to_string());
            sqlx::query("UPDATE project_members SET favorite = $1, view = COALESCE(CAST($2 AS TEXT), view) WHERE project_id = $3")
                .bind(project.favorite as i64)
                .bind(view.filter(|view| view.len() <= 1000))
                .bind(&import_id)
                .execute(&mut *tx)
                .await?;
            import_id.clone()
        };
        // All of it arrived before, also when the first one was deleted since.
        if project.inbox
            && (id_taken(&mut tx, "tasks", &import_id).await?
                || id_taken(&mut tx, "deleted_tasks", &import_id).await?)
        {
            continue;
        }
        if let Some(key) = project.key.filter(|key| key.len() <= 200) {
            sqlx::query(
                "INSERT INTO imports (user_id, key, project_id, at) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (user_id, key, project_id) DO UPDATE SET at = $4",
            )
            .bind(&user.id)
            .bind(key)
            .bind(&project_id)
            .bind(now())
            .execute(&mut *tx)
            .await?;
        }

        let open = project.tasks.iter().filter(|t| t.completed_at.is_none());
        app.require_room(&mut tx, &project_id, open.count()).await?;
        let mut sections = vec![];
        for name in &project.sections {
            let name = clean_text(name, "Section name", 120)?;
            // The inbox can have it already.
            let found: Option<String> = sqlx::query_scalar(
                "SELECT id FROM sections WHERE project_id = $1 AND name = $2 ORDER BY position LIMIT 1",
            )
            .bind(&project_id)
            .bind(&name)
            .fetch_optional(&mut *tx)
            .await?;
            sections.push(match found.filter(|_| project.inbox) {
                Some(id) => id,
                None => projects::insert_section(&mut tx, new_id(), &project_id, &name).await?,
            });
        }
        let mut position: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), 0) FROM tasks WHERE project_id = $1",
        )
        .bind(&project_id)
        .fetch_one(&mut *tx)
        .await?;
        let mut added: Vec<Task> = vec![];
        let mut waits = vec![];
        for item in project.tasks {
            let id = if added.is_empty() && project.inbox {
                import_id.clone()
            } else {
                new_id()
            };
            position += 1;
            let mut task = Task::new(id, project_id.clone(), &user.id);
            task.position = position;
            task.created_at = happened_ever(item.task.at);
            task.completed_at = item.completed_at.map(|at| happened_ever(Some(at)));
            let unknown = || Error::bad("Invalid import");
            let mut fields = item.task;
            if let Some(parent) = item.parent {
                fields.parent_id = Some(Some(added.get(parent).ok_or_else(unknown)?.id.clone()));
            } else if let Some(section) = item.section {
                fields.section_id = Some(Some(sections.get(section).ok_or_else(unknown)?.clone()));
            }
            if fields.content.is_none() {
                return Err(unknown());
            }
            if item.mine {
                fields.assignee_id = Some(Some(user.id.clone()));
            }
            let guest = item.guest_name;
            task.guest_name =
                guest.map(|name| name.chars().filter(|c| !c.is_control()).take(120).collect());
            fields.apply(&mut tx, &user.id, &mut task).await?;
            tasks::insert(&mut tx, &task).await?;
            for comment in item.comments {
                sqlx::query(
                    "INSERT INTO comments (id, task_id, user_id, content, created_at)
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(new_id())
                .bind(&task.id)
                .bind(&user.id)
                .bind(clean_text(&comment.content, "Comment", 20_000)?)
                .bind(happened_ever(comment.at))
                .execute(&mut *tx)
                .await?;
            }
            // Subtasks that were completed along with a task don't count.
            let along = item.parent.is_some_and(|parent| {
                added[parent].completed_at.is_some()
                    && added[parent].completed_at == task.completed_at
            });
            if let Some(done) = item.done {
                let mut was = task.clone();
                for ImportDone { at, due_date } in done {
                    was.due_date = due_date.filter(|date| tasks::parse_date(date).is_ok());
                    let at = happened_ever(Some(at));
                    tasks::insert_completion(&mut tx, &user.id, &was, at).await?;
                }
            } else if let (Some(at), false) = (task.completed_at, along) {
                tasks::insert_completion(&mut tx, &user.id, &task, at).await?;
            }
            waits.extend(item.waits_for.map(|other| (added.len(), other)));
            added.push(task);
        }
        let id = |index: usize| added.get(index).map(|task| task.id.clone());
        let waits: Vec<_> = waits
            .into_iter()
            .filter_map(|(task, other)| Some((id(task)?, id(other)?)))
            .collect();
        waiting::wait_again(&mut tx, &project_id, &waits).await?;
    }
    let action = format!("Imported {count} tasks");
    audit::record(&mut tx, Area::Data, &user.id, &action).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(Json(json!({ "tasks": count })))
}
