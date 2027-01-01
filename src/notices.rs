//! The panel with notifications in the app. Everyone has these, also without
//! getting anything on a device, for which see `notify.rs`.

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};

use crate::{
    App,
    auth::User,
    changes::Change,
    db::{Conn, DAY_MS, new_id, now},
    error::{Error, Result},
};

/// Long enough for a holiday.
pub const KEEP_MS: i64 = 90 * DAY_MS;
/// The app shows "99+" for this many.
const MAX_UNREAD: i64 = 100;

#[derive(Default)]
pub struct New<'a> {
    pub user_id: &'a str,
    pub kind: &'a str,
    pub task_id: Option<&'a str>,
    pub comment_id: Option<&'a str>,
    pub project_id: Option<&'a str>,
    pub actor_id: Option<&'a str>,
    pub actor: Option<&'a str>,
    pub body: String,
    pub due: Option<&'a str>,
    /// What went wrong, if it goes away once that is solved.
    pub problem: Option<&'a str>,
}

pub async fn add(conn: &mut Conn, new: New<'_>) -> Result<()> {
    sqlx::query(
        "INSERT INTO notices (id, user_id, kind, task_id, comment_id, project_id, actor_id, actor,
            body, due, at, problem)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(new_id())
    .bind(new.user_id)
    .bind(new.kind)
    .bind(new.task_id)
    .bind(new.comment_id)
    .bind(new.project_id)
    .bind(new.actor_id)
    .bind(new.actor)
    .bind(new.body)
    .bind(new.due)
    .bind(now())
    .bind(new.problem)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Nobody has to do something about a problem anymore. Tells whether they had to.
pub async fn solved(conn: &mut Conn, user_id: &str, problem: &str) -> Result<bool> {
    let done = sqlx::query("DELETE FROM notices WHERE user_id = $1 AND problem = $2")
        .bind(user_id)
        .bind(problem)
        .execute(conn)
        .await?;
    Ok(done.rows_affected() > 0)
}

/// Tell the owner of a project that someone joined.
pub async fn joined(conn: &mut Conn, project_id: &str, user_id: &str) -> Result<()> {
    let people: Option<(String, String)> = sqlx::query_as(
        "SELECT p.owner_id, u.name FROM projects p JOIN users u ON u.id = $1
         WHERE p.id = $2 AND p.owner_id <> $1",
    )
    .bind(user_id)
    .bind(project_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((owner, name)) = people else {
        return Ok(());
    };
    let new = New {
        user_id: &owner,
        kind: "joined",
        project_id: Some(project_id),
        actor_id: Some(user_id),
        actor: Some(&name),
        ..Default::default()
    };
    add(conn, new).await
}

/// Nobody has to look at what these changes took care of.
pub async fn settle(conn: &mut Conn, changes: &[Change]) -> Result<()> {
    for change in changes {
        let (Some(before), Some(after)) = (&change.before, &change.after) else {
            continue;
        };
        if let Some(assignee) = &before.assignee_id
            && after.assignee_id.as_ref() != Some(assignee)
        {
            sqlx::query(
                "DELETE FROM notices WHERE task_id = $1 AND user_id = $2 AND read_at IS NULL
                    AND kind IN ('assigned', 'turn')",
            )
            .bind(&change.id)
            .bind(assignee)
            .execute(&mut *conn)
            .await?;
        }
        let done = crate::activity::completed(change);
        let moved = before.due_date != after.due_date || before.due_time != after.due_time;
        if done || moved {
            sqlx::query(
                "UPDATE notices SET read_at = $1 WHERE task_id = $2 AND read_at IS NULL
                    AND (kind = 'due' OR ($3 = 1 AND kind IN ('assigned', 'turn')))",
            )
            .bind(now())
            .bind(&change.id)
            .bind(done as i64)
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// Leaves out what is in projects that they left.
const FROM_VISIBLE: &str = "FROM notices n LEFT JOIN tasks t ON t.id = n.task_id
     JOIN projects p ON p.id = COALESCE(t.project_id, n.project_id)
     JOIN project_members m ON m.project_id = p.id AND m.user_id = n.user_id
     WHERE n.user_id = $1";

/// What each unread one is about, a task or a project. The latest come first.
pub async fn unread(conn: &mut Conn, user_id: &str) -> Result<Vec<String>> {
    let sql = format!(
        "SELECT COALESCE(n.task_id, n.project_id) {FROM_VISIBLE} AND n.read_at IS NULL
         ORDER BY n.id DESC LIMIT {MAX_UNREAD}"
    );
    let query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(user_id);
    Ok(query.fetch_all(&mut *conn).await?)
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Notice {
    id: String,
    kind: String,
    task_id: Option<String>,
    project_id: String,
    /// The name of the task or project.
    name: String,
    actor_id: Option<String>,
    actor: Option<String>,
    body: String,
    due: Option<String>,
    at: i64,
    read_at: Option<i64>,
}

#[derive(Deserialize)]
pub struct Search {
    cursor: Option<String>,
    limit: Option<usize>,
}

#[derive(Serialize)]
pub struct Page {
    items: Vec<Notice>,
    next_cursor: Option<String>,
}

pub async fn list(
    State(app): State<App>,
    user: User,
    Query(search): Query<Search>,
) -> Result<Json<Page>> {
    let limit = search.limit.unwrap_or(30).clamp(1, 100);
    let sql = format!(
        "SELECT n.id, n.kind, n.task_id, p.id AS project_id, COALESCE(t.content, m.own_name, p.name) AS name,
            n.actor_id, n.actor, n.body, n.due, n.at, n.read_at
         {FROM_VISIBLE} AND n.id < $2 ORDER BY n.id DESC LIMIT {}",
        limit + 1
    );
    let mut conn = app.db.acquire().await?;
    let mut items: Vec<Notice> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&user.id)
        // After all IDs, in any language.
        .bind(search.cursor.unwrap_or_else(|| "zzzz".into()))
        .fetch_all(&mut *conn)
        .await?;
    for item in &mut items {
        if item.task_id.is_some() {
            item.name = crate::notify::plain_name(&item.name);
        }
    }
    let more = items.len() > limit;
    items.truncate(limit);
    let next_cursor = items.last().filter(|_| more).map(|last| last.id.clone());
    Ok(Json(Page { items, next_cursor }))
}

/// Which ones. Only one of these is used.
#[derive(Deserialize)]
pub struct Read {
    ids: Option<Vec<String>>,
    task_id: Option<String>,
    /// This one and everything before it, for what someone could see.
    until: Option<String>,
}

pub async fn read(
    State(app): State<App>,
    user: User,
    Json(input): Json<Read>,
) -> Result<StatusCode> {
    let (condition, values) = match input {
        Read { ids: Some(ids), .. } => ("id = $3", ids),
        Read {
            task_id: Some(id), ..
        } => ("task_id = $3", vec![id]),
        Read {
            until: Some(id), ..
        } => ("id <= $3", vec![id]),
        _ => return Err(Error::bad("Say which notifications")),
    };
    if values.len() > 200 {
        return Err(Error::bad("These are too many at once"));
    }
    let sql = format!(
        "UPDATE notices SET read_at = $1 WHERE user_id = $2 AND read_at IS NULL AND {condition}"
    );
    let mut tx = app.write().await?;
    let mut count = 0;
    for value in values {
        let done = sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
            .bind(now())
            .bind(&user.id)
            .bind(value)
            .execute(&mut *tx)
            .await?;
        count += done.rows_affected();
    }
    tx.commit().await?;
    if count > 0 {
        app.hub.notify([user.id]);
    }
    Ok(StatusCode::NO_CONTENT)
}
