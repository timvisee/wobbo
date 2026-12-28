//! Tasks, subtasks, labels and comments.

use std::collections::{BTreeSet, HashMap};

use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    auth::{User, clean_text},
    db::{Conn, client_id, happened, id_taken},
    error::{Error, Result},
    projects::require_member,
    recurrence::Rule,
};

#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct Task {
    id: String,
    project_id: String,
    section_id: Option<String>,
    parent_id: Option<String>,
    content: String,
    description: String,
    /// From 1, most urgent, to 4.
    priority: i64,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<String>,
    assignee_id: Option<String>,
    created_by: Option<String>,
    position: i64,
    completed_at: Option<i64>,
    created_at: i64,
    #[sqlx(skip)]
    labels: BTreeSet<String>,
    #[sqlx(default)]
    comment_count: i64,
}

/// Select tasks in projects that the user, `$1`, has access to.
const SELECT_TASK: &str = "SELECT t.*,
        (SELECT COUNT(*) FROM comments c WHERE c.task_id = t.id) AS comment_count
     FROM tasks t
     JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
     LEFT JOIN tasks parent ON parent.id = t.parent_id";
const SELECT_LABELS: &str = "SELECT l.task_id, l.name FROM task_labels l
     JOIN tasks t ON t.id = l.task_id
     JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
     LEFT JOIN tasks parent ON parent.id = t.parent_id";

/// Load tasks matching a condition, which may use `$2`.
async fn load(conn: &mut Conn, user_id: &str, condition: &str, arg: &str) -> Result<Vec<Task>> {
    let sql = format!(
        "{SELECT_TASK} WHERE CAST($2 AS TEXT) IS NOT NULL AND ({condition}) ORDER BY t.position, t.id"
    );
    let mut tasks: Vec<Task> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(arg)
        .fetch_all(&mut *conn)
        .await?;
    let sql = format!("{SELECT_LABELS} WHERE CAST($2 AS TEXT) IS NOT NULL AND ({condition})");
    let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(arg)
        .fetch_all(conn)
        .await?;
    let mut labels: HashMap<String, BTreeSet<String>> = HashMap::new();
    for (task_id, name) in rows {
        labels.entry(task_id).or_default().insert(name);
    }
    for task in &mut tasks {
        task.labels = labels.remove(&task.id).unwrap_or_default();
    }
    Ok(tasks)
}

/// Open tasks, plus completed subtasks of open tasks.
pub async fn load_open(conn: &mut Conn, user_id: &str) -> Result<Vec<Task>> {
    let condition =
        "t.completed_at IS NULL OR (parent.id IS NOT NULL AND parent.completed_at IS NULL)";
    load(conn, user_id, condition, "").await
}

async fn find(conn: &mut Conn, user_id: &str, id: &str) -> Result<Task> {
    load(conn, user_id, "t.id = $2", id)
        .await?
        .pop()
        .ok_or_else(Error::not_found)
}

/// Distinguish a missing field from an explicit null.
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskInput {
    /// Only used when creating a task, see `client_id`.
    id: Option<String>,
    /// When the task was created, in case that was offline.
    at: Option<i64>,
    content: Option<String>,
    description: Option<String>,
    priority: Option<i64>,
    project_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    section_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    parent_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    due_date: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    due_time: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    recurrence: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    assignee_id: Option<Option<String>>,
    labels: Option<Vec<String>>,
}

fn parse_date(date: &str) -> Result<NaiveDate> {
    // Chrono accepts missing zeros, but we compare dates as text.
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        .filter(|parsed| parsed.format("%Y-%m-%d").to_string() == date)
        .ok_or_else(|| Error::bad("Invalid date"))
}

fn check_time(time: &str) -> Result<()> {
    NaiveTime::parse_from_str(time, "%H:%M")
        .ok()
        .filter(|parsed| parsed.format("%H:%M").to_string() == time)
        .map(|_| ())
        .ok_or_else(|| Error::bad("Invalid time"))
}

impl TaskInput {
    /// Apply this input to a task, validating the result.
    async fn apply(self, conn: &mut Conn, user_id: &str, task: &mut Task) -> Result<()> {
        if let Some(content) = self.content {
            task.content = clean_text(&content, "Task name", 2000)?;
        }
        if let Some(description) = self.description {
            if description.chars().count() > 20_000 {
                return Err(Error::bad("Description is too long"));
            }
            task.description = description.trim().to_owned();
        }
        if let Some(priority) = self.priority {
            if !(1..=4).contains(&priority) {
                return Err(Error::bad("Priority must be between 1 and 4"));
            }
            task.priority = priority;
        }
        if let Some(labels) = self.labels {
            task.labels = labels
                .iter()
                .map(|label| {
                    let label = clean_text(label.trim_start_matches('@'), "Label", 60)?;
                    Ok(label.split_whitespace().collect::<Vec<_>>().join("-"))
                })
                .collect::<Result<_>>()?;
        }

        // Schedule.
        if let Some(date) = self.due_date {
            task.due_date = date;
        }
        if let Some(time) = self.due_time {
            task.due_time = time;
        }
        if let Some(recurrence) = self.recurrence {
            task.recurrence = recurrence;
        }
        match &task.due_date {
            Some(date) => {
                parse_date(date)?;
            }
            // A time or schedule means nothing without a date.
            None => {
                task.due_time = None;
                task.recurrence = None;
            }
        }
        if let Some(time) = &task.due_time {
            check_time(time)?;
        }
        if task
            .recurrence
            .as_deref()
            .is_some_and(|rule| Rule::parse(rule).is_none())
        {
            return Err(Error::bad("Invalid recurring schedule"));
        }

        // Location. Subtasks always live with their parent.
        let moved = self
            .project_id
            .as_ref()
            .is_some_and(|id| *id != task.project_id);
        if let Some(project_id) = self.project_id {
            task.project_id = project_id;
        }
        if moved {
            task.section_id = None;
            task.parent_id = None;
        }
        if let Some(section_id) = self.section_id {
            // Moving a subtask to a section makes it a task of its own.
            if section_id != task.section_id {
                task.parent_id = None;
            }
            task.section_id = section_id;
        }
        if let Some(parent_id) = self.parent_id {
            task.parent_id = parent_id;
        }
        if let Some(parent_id) = &task.parent_id {
            let parent = find(conn, user_id, parent_id).await?;
            let children: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM tasks WHERE parent_id = $1")
                    .bind(&task.id)
                    .fetch_one(&mut *conn)
                    .await?;
            if parent.parent_id.is_some() || parent.id == task.id || children > 0 {
                return Err(Error::bad("Subtasks can't have subtasks of their own"));
            }
            task.project_id = parent.project_id;
            task.section_id = parent.section_id;
        }
        require_member(conn, user_id, &task.project_id).await?;
        if let Some(section_id) = &task.section_id {
            let found: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sections WHERE id = $1 AND project_id = $2",
            )
            .bind(section_id)
            .bind(&task.project_id)
            .fetch_one(&mut *conn)
            .await?;
            if found == 0 {
                return Err(Error::bad("This section is not part of the project"));
            }
        }

        let explicit_assignee = self.assignee_id.is_some();
        if let Some(assignee_id) = self.assignee_id {
            task.assignee_id = assignee_id;
        }
        if let Some(assignee_id) = &task.assignee_id
            && require_member(conn, assignee_id, &task.project_id)
                .await
                .is_err()
        {
            if explicit_assignee {
                return Err(Error::bad("This person has no access to the project"));
            }
            task.assignee_id = None;
        }
        Ok(())
    }
}

/// Write all mutable fields, and keep subtasks next to their parent.
async fn save(conn: &mut Conn, task: &Task) -> Result<()> {
    sqlx::query(
        "UPDATE tasks SET project_id = $1, section_id = $2, parent_id = $3, content = $4,
            description = $5, priority = $6, due_date = $7, due_time = $8, recurrence = $9,
            assignee_id = $10
         WHERE id = $11",
    )
    .bind(&task.project_id)
    .bind(&task.section_id)
    .bind(&task.parent_id)
    .bind(&task.content)
    .bind(&task.description)
    .bind(task.priority)
    .bind(&task.due_date)
    .bind(&task.due_time)
    .bind(&task.recurrence)
    .bind(&task.assignee_id)
    .bind(&task.id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("UPDATE tasks SET project_id = $1, section_id = $2 WHERE parent_id = $3")
        .bind(&task.project_id)
        .bind(&task.section_id)
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "UPDATE tasks SET assignee_id = NULL WHERE parent_id = $1 AND assignee_id NOT IN
            (SELECT user_id FROM project_members WHERE project_id = $2)",
    )
    .bind(&task.id)
    .bind(&task.project_id)
    .execute(&mut *conn)
    .await?;
    save_labels(conn, task).await
}

async fn save_labels(conn: &mut Conn, task: &Task) -> Result<()> {
    sqlx::query("DELETE FROM task_labels WHERE task_id = $1")
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    for label in &task.labels {
        sqlx::query("INSERT INTO task_labels (task_id, name) VALUES ($1, $2)")
            .bind(&task.id)
            .bind(label)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

pub async fn create(
    State(app): State<App>,
    user: User,
    Json(mut input): Json<TaskInput>,
) -> Result<Json<Task>> {
    let mut tx = app.db.begin().await?;
    if input.content.is_none() {
        return Err(Error::bad("Task name can't be empty"));
    }
    let id = client_id(input.id.take())?;
    if id_taken(&mut tx, "tasks", &id).await? {
        return Ok(Json(find(&mut tx, &user.id, &id).await?));
    }
    // Default to the inbox. A parent decides the project by itself.
    let project_id = match input.project_id.take() {
        Some(id) => id,
        None => {
            sqlx::query_scalar("SELECT id FROM projects WHERE owner_id = $1 AND is_inbox = 1")
                .bind(&user.id)
                .fetch_one(&mut *tx)
                .await?
        }
    };
    let mut task = Task {
        id,
        project_id,
        section_id: None,
        parent_id: None,
        content: String::new(),
        description: String::new(),
        priority: 4,
        due_date: None,
        due_time: None,
        recurrence: None,
        assignee_id: None,
        created_by: Some(user.id.clone()),
        position: 0,
        completed_at: None,
        created_at: happened(input.at),
        labels: BTreeSet::new(),
        comment_count: 0,
    };
    input.apply(&mut tx, &user.id, &mut task).await?;
    task.position = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position), 0) + 1 FROM tasks WHERE project_id = $1",
    )
    .bind(&task.project_id)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO tasks (id, project_id, section_id, parent_id, content, description, priority,
            due_date, due_time, recurrence, assignee_id, created_by, position, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
    )
    .bind(&task.id)
    .bind(&task.project_id)
    .bind(&task.section_id)
    .bind(&task.parent_id)
    .bind(&task.content)
    .bind(&task.description)
    .bind(task.priority)
    .bind(&task.due_date)
    .bind(&task.due_time)
    .bind(&task.recurrence)
    .bind(&task.assignee_id)
    .bind(&task.created_by)
    .bind(task.position)
    .bind(task.created_at)
    .execute(&mut *tx)
    .await?;
    save_labels(&mut tx, &task).await?;
    // An open subtask of a completed task would be impossible to find.
    sqlx::query("UPDATE tasks SET completed_at = NULL WHERE id = $1")
        .bind(&task.parent_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    Ok(Json(task))
}

pub async fn update(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<TaskInput>,
) -> Result<Json<Task>> {
    let mut tx = app.db.begin().await?;
    let mut task = find(&mut tx, &user.id, &id).await?;
    let old_project = task.project_id.clone();
    input.apply(&mut tx, &user.id, &mut task).await?;
    save(&mut tx, &task).await?;
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    if old_project != task.project_id {
        app.notify_project(&old_project).await?;
    }
    Ok(Json(task))
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.db.begin().await?;
    let task = find(&mut tx, &user.id, &id).await?;
    sqlx::query("DELETE FROM tasks WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Complete {
    /// Today in the timezone of the user.
    today: String,
    /// The date that is being completed. Prevents skipping an occurrence of a
    /// recurring task when it was completed by someone else in the meantime,
    /// or when a request is sent again.
    due_date: Option<String>,
    /// When the task was completed, in case that was offline.
    at: Option<i64>,
}

/// Complete a task along with its subtasks. A recurring task moves on to its
/// next occurrence instead, with its subtasks reset.
pub async fn complete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<Complete>,
) -> Result<StatusCode> {
    let today = parse_date(&input.today)?;
    let mut tx = app.db.begin().await?;
    let task = find(&mut tx, &user.id, &id).await?;
    let other_occurrence =
        task.recurrence.is_some() && input.due_date.is_some() && input.due_date != task.due_date;
    if task.completed_at.is_some() || other_occurrence {
        return Ok(StatusCode::NO_CONTENT);
    }
    let next = match (&task.recurrence, &task.due_date) {
        (Some(rule), Some(due)) => {
            Rule::parse(rule).and_then(|rule| rule.next(parse_date(due).ok()?, today))
        }
        _ => None,
    };
    if let Some(next) = next {
        sqlx::query("UPDATE tasks SET due_date = $1 WHERE id = $2")
            .bind(next.format("%Y-%m-%d").to_string())
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE tasks SET completed_at = NULL WHERE parent_id = $1")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(
            "UPDATE tasks SET completed_at = $1
             WHERE (id = $2 OR parent_id = $2) AND completed_at IS NULL",
        )
        .bind(happened(input.at))
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Undo a completion, including subtasks that were completed along with it.
pub async fn reopen(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.db.begin().await?;
    let task = find(&mut tx, &user.id, &id).await?;
    // An open subtask of a completed task would be impossible to find.
    let parent = task.parent_id.as_deref().unwrap_or("");
    sqlx::query(
        "UPDATE tasks SET completed_at = NULL
         WHERE id = $1 OR id = $2 OR (parent_id = $1 AND completed_at = $3)",
    )
    .bind(&id)
    .bind(parent)
    .bind(task.completed_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Reorder {
    ids: Vec<String>,
    /// Move one of the tasks to this list, which has the given order.
    target: Option<Target>,
}

#[derive(Deserialize)]
struct Target {
    task_id: String,
    project_id: String,
    section_id: Option<String>,
}

pub async fn reorder(
    State(app): State<App>,
    user: User,
    Json(input): Json<Reorder>,
) -> Result<StatusCode> {
    let mut tx = app.db.begin().await?;
    let mut touched = BTreeSet::new();
    for (position, id) in input.ids.iter().enumerate() {
        // The order may be outdated. Skip tasks that are gone by now.
        let Ok(mut task) = find(&mut tx, &user.id, id).await else {
            continue;
        };
        touched.insert(task.project_id.clone());
        if let Some(target) = &input.target {
            if target.task_id == *id {
                let input = TaskInput {
                    project_id: Some(target.project_id.clone()),
                    section_id: Some(target.section_id.clone()),
                    ..Default::default()
                };
                input.apply(&mut tx, &user.id, &mut task).await?;
                save(&mut tx, &task).await?;
                touched.insert(target.project_id.clone());
            } else if task.project_id != target.project_id {
                continue;
            }
        }
        sqlx::query("UPDATE tasks SET position = $1 WHERE id = $2")
            .bind(position as i64)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    if touched.is_empty() {
        return Err(Error::not_found());
    }
    tx.commit().await?;
    for project_id in touched {
        app.notify_project(&project_id).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Completed {
    project_id: Option<String>,
}

/// The most recently completed tasks.
pub async fn completed(
    State(app): State<App>,
    user: User,
    Query(query): Query<Completed>,
) -> Result<Json<Vec<Task>>> {
    let sql = format!(
        "{SELECT_TASK} WHERE t.completed_at IS NOT NULL AND ($2 = '' OR t.project_id = $2)
         ORDER BY t.completed_at DESC, t.id LIMIT 200"
    );
    Ok(Json(
        sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(user.id)
            .bind(query.project_id.unwrap_or_default())
            .fetch_all(&app.db)
            .await?,
    ))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Comment {
    id: String,
    user_id: Option<String>,
    user_name: Option<String>,
    content: String,
    created_at: i64,
}

pub async fn comments(
    State(app): State<App>,
    user: User,
    Path(task_id): Path<String>,
) -> Result<Json<Vec<Comment>>> {
    let mut tx = app.db.begin().await?;
    find(&mut tx, &user.id, &task_id).await?;
    Ok(Json(
        sqlx::query_as(
            "SELECT c.id, c.user_id, u.name AS user_name, c.content, c.created_at
             FROM comments c LEFT JOIN users u ON u.id = c.user_id
             WHERE c.task_id = $1 ORDER BY c.created_at, c.id",
        )
        .bind(task_id)
        .fetch_all(&mut *tx)
        .await?,
    ))
}

#[derive(Deserialize)]
pub struct CommentInput {
    id: Option<String>,
    at: Option<i64>,
    content: String,
}

pub async fn create_comment(
    State(app): State<App>,
    user: User,
    Path(task_id): Path<String>,
    Json(input): Json<CommentInput>,
) -> Result<Json<Value>> {
    let content = clean_text(&input.content, "Comment", 20_000)?;
    let mut tx = app.db.begin().await?;
    let task = find(&mut tx, &user.id, &task_id).await?;
    let id = client_id(input.id)?;
    if id_taken(&mut tx, "comments", &id).await? {
        return Ok(Json(json!({ "id": id })));
    }
    sqlx::query(
        "INSERT INTO comments (id, task_id, user_id, content, created_at) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(&id)
    .bind(task_id)
    .bind(user.id)
    .bind(content)
    .bind(happened(input.at))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    Ok(Json(json!({ "id": id })))
}

/// Delete one of your own comments.
pub async fn delete_comment(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.db.begin().await?;
    let project_id: Option<String> = sqlx::query_scalar(
        "SELECT t.project_id FROM comments c JOIN tasks t ON t.id = c.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         WHERE c.id = $2 AND c.user_id = $1",
    )
    .bind(&user.id)
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?;
    let project_id = project_id.ok_or_else(Error::not_found)?;
    sqlx::query("DELETE FROM comments WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
