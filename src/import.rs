//! Adds many projects and tasks at once. Clients read the files of other apps
//! and send what they found, see `web/src/lib/import.ts`.

use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{User, clean_text},
    db::{client_id, happened_ever, id_taken, new_id},
    error::{Error, Result},
    look, projects,
    tasks::{self, Task, TaskInput},
    waiting,
};

/// Size of the largest import, in bytes and tasks.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_TASKS: usize = 20_000;

#[derive(Deserialize)]
pub struct Import {
    projects: Vec<ImportProject>,
}

#[derive(Deserialize)]
struct ImportProject {
    /// Chosen by the client, to recognize an import that is sent again.
    id: String,
    /// Put the tasks in the inbox rather than in a new project.
    inbox: bool,
    name: String,
    color: String,
    layout: String,
    look: Option<look::Look>,
    archived: bool,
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
    comments: Vec<ImportComment>,
}

#[derive(Deserialize)]
struct ImportComment {
    content: String,
    at: Option<i64>,
}

/// Import everything, or nothing if there is a problem.
pub async fn import(
    State(app): State<App>,
    user: User,
    Json(input): Json<Import>,
) -> Result<Json<Value>> {
    let count: usize = input.projects.iter().map(|p| p.tasks.len()).sum();
    if count > MAX_TASKS {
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
            look::copy(&mut tx, &import_id, project.look).await?;
            sqlx::query("UPDATE projects SET archived = $1 WHERE id = $2")
                .bind(project.archived as i64)
                .bind(&import_id)
                .execute(&mut *tx)
                .await?;
            import_id.clone()
        };
        if project.inbox && id_taken(&mut tx, "tasks", &import_id).await? {
            continue;
        }

        let open = project.tasks.iter().filter(|t| t.completed_at.is_none());
        app.require_room(&mut tx, &project_id, open.count()).await?;
        let mut sections = vec![];
        for name in &project.sections {
            let name = clean_text(name, "Section name", 120)?;
            sections.push(projects::insert_section(&mut tx, new_id(), &project_id, &name).await?);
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
            if let (Some(at), false) = (task.completed_at, along) {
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
