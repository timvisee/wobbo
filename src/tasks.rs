//! Tasks, subtasks, labels and comments.

use std::collections::{BTreeSet, HashMap, HashSet};

use anyhow::Context;
use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use chrono::{NaiveDate, NaiveTime};
use futures_util::TryStreamExt;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    auth::{User, clean_text},
    db::{Conn, client_id, happened, happened_ever, id_taken, new_id, now},
    error::{Error, Result},
    projects::{self, inbox_id, require_member},
    recurrence::Rule,
    turns::{self, Turns},
    waiting,
};

#[derive(Clone, Debug, Serialize, Deserialize, sqlx::FromRow)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub section_id: Option<String>,
    pub parent_id: Option<String>,
    pub content: String,
    pub description: String,
    /// From 1, most urgent, to 4.
    pub priority: i64,
    pub due_date: Option<String>,
    pub due_time: Option<String>,
    pub recurrence: Option<String>,
    pub assignee_id: Option<String>,
    pub created_by: Option<String>,
    pub position: i64,
    pub completed_at: Option<i64>,
    pub created_at: i64,
    /// Left out of lists before this day.
    pub wait_until: Option<String>,
    /// Left out of lists until this task is done, which can be in another project.
    pub waits_for: Option<String>,
    #[sqlx(skip)]
    pub labels: BTreeSet<String>,
    #[sqlx(default)]
    pub comment_count: i64,
    /// Who take turns when it repeats, see `turns`.
    #[serde(default)]
    #[sqlx(try_from = "Option<String>")]
    pub turns: Turns,
    /// When it was last completed, also when it repeats.
    #[serde(default)]
    #[sqlx(default)]
    pub last_done_at: Option<i64>,
    /// Who added it through a guest link. Empty if they didn't say.
    #[serde(default)]
    pub guest_name: Option<String>,
}

impl Task {
    pub fn new(id: String, project_id: String, user_id: &str) -> Self {
        Self {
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
            created_by: Some(user_id.to_owned()),
            position: 0,
            completed_at: None,
            created_at: now(),
            wait_until: None,
            waits_for: None,
            labels: BTreeSet::new(),
            comment_count: 0,
            turns: Turns::default(),
            last_done_at: None,
            guest_name: None,
        }
    }
}

/// Select tasks in projects that the user, `$1`, has access to.
/// All of `Task`, except for its labels.
const TASK_COLUMNS: &str = "t.*,
        (SELECT COUNT(*) FROM comments c WHERE c.task_id = t.id) AS comment_count,
        (SELECT MAX(d.at) FROM (
            SELECT completed_at AS at FROM completions WHERE task_id = t.id
            UNION ALL SELECT completed_at FROM guest_completions WHERE task_id = t.id
         ) d) AS last_done_at";
const MINE: &str = "FROM tasks t
     JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1";
const SELECT_LABELS: &str = "SELECT l.task_id, l.name FROM task_labels l
     JOIN tasks t ON t.id = l.task_id
     JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1";

/// How deep tasks can be nested, including the one at the top.
pub const MAX_LEVELS: usize = 6;

/// The IDs of a task and everything below it, to use after `IN`.
pub fn tree(id: &str) -> String {
    format!(
        "(WITH RECURSIVE tree (id) AS (
            SELECT id FROM tasks WHERE id = {id}
            UNION SELECT child.id FROM tasks child JOIN tree ON child.parent_id = tree.id
         ) SELECT id FROM tree)"
    )
}

/// How many open tasks there are in a task, with itself.
async fn open_in(conn: &mut Conn, id: &str) -> Result<usize> {
    let sql = format!(
        "SELECT COUNT(*) FROM tasks WHERE id IN {} AND completed_at IS NULL",
        tree("$1")
    );
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(conn)
        .await?;
    Ok(count.max(1) as usize)
}

/// The IDs of a task and those that it is part of, to use after `IN`.
fn path(id: &str) -> String {
    format!(
        "(WITH RECURSIVE path (id, parent_id) AS (
            SELECT id, parent_id FROM tasks WHERE id = {id}
            UNION SELECT up.id, up.parent_id FROM tasks up JOIN path ON up.id = path.parent_id
         ) SELECT id FROM path)"
    )
}

/// Whether a task has subtasks that are still open.
pub async fn has_open_below(conn: &mut Conn, id: &str) -> Result<bool> {
    let sql = format!(
        "SELECT COUNT(*) FROM tasks WHERE id IN {} AND id <> $1 AND completed_at IS NULL",
        tree("$1")
    );
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(conn)
        .await?;
    Ok(count > 0)
}

/// The IDs of a task and those that it is part of.
pub async fn ids_above(conn: &mut Conn, id: &str) -> Result<Vec<String>> {
    let sql = format!("SELECT id FROM tasks WHERE id IN {}", path("$1"));
    let ids = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
    Ok(ids.bind(id).fetch_all(conn).await?)
}

/// How many levels a task that was deleted has. Parents come first.
fn levels(tasks: &[Task]) -> usize {
    let mut levels: HashMap<&str, usize> = HashMap::new();
    for task in tasks {
        let above = task.parent_id.as_deref().and_then(|id| levels.get(id));
        let level = above.unwrap_or(&0) + 1;
        levels.insert(&task.id, level);
    }
    levels.into_values().max().unwrap_or(0)
}

/// Whether something that a task is part of is still open.
pub async fn is_in_open(conn: &mut Conn, id: &str) -> Result<bool> {
    let sql = format!(
        "SELECT COUNT(*) FROM tasks WHERE id IN {} AND completed_at IS NULL",
        path("$1")
    );
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(conn)
        .await?;
    Ok(count > 0)
}

/// Check that a task can become part of another one.
async fn check_nesting(conn: &mut Conn, id: &str, parent_id: &str) -> Result<()> {
    let above = ids_above(conn, parent_id).await?;
    if above.iter().any(|above| above == id) {
        return Err(Error::bad("A task can't be a subtask of itself"));
    }
    let below: i64 = sqlx::query_scalar(
        "WITH RECURSIVE tree (id, level) AS (
            SELECT id, CAST(1 AS BIGINT) FROM tasks WHERE id = $1
            UNION ALL
            SELECT child.id, tree.level + 1 FROM tasks child JOIN tree ON child.parent_id = tree.id
            WHERE tree.level <= 10
         ) SELECT COALESCE(MAX(level), 1) FROM tree",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;
    if above.len() + below as usize > MAX_LEVELS {
        return Err(Error::bad(format!(
            "Subtasks can be at most {} levels deep",
            MAX_LEVELS - 1
        )));
    }
    Ok(())
}

/// Reopen everything that an open task is part of. It would be impossible to
/// find otherwise.
pub async fn reopen_above(conn: &mut Conn, id: &str) -> Result<()> {
    let sql = format!(
        "UPDATE tasks SET completed_at = NULL WHERE id IN {}",
        path("$1")
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Load tasks matching a condition, which may use `$2`.
async fn load(conn: &mut Conn, user_id: &str, condition: &str, arg: &str) -> Result<Vec<Task>> {
    let condition = format!("CAST($2 AS TEXT) IS NOT NULL AND ({condition})");
    let tasks = format!("SELECT {TASK_COLUMNS} {MINE} WHERE {condition}");
    let labels = format!("{SELECT_LABELS} WHERE {condition}");
    load_with(conn, user_id, tasks, labels, arg).await
}

/// Load the tasks that a query gives the IDs of, which may use `$2`. SQLite starts
/// at those because of the cross join, instead of at everything that the user has.
async fn load_ids(conn: &mut Conn, user_id: &str, ids: &str, arg: &str) -> Result<Vec<Task>> {
    let condition = format!(
        "m.project_id = t.project_id AND m.user_id = $1
         AND CAST($2 AS TEXT) IS NOT NULL AND t.id IN {ids}"
    );
    let tasks = format!(
        "SELECT {TASK_COLUMNS} FROM tasks t CROSS JOIN project_members m WHERE {condition}"
    );
    let labels = format!(
        "SELECT l.task_id, l.name
         FROM tasks t CROSS JOIN project_members m CROSS JOIN task_labels l
         WHERE {condition} AND l.task_id = t.id"
    );
    load_with(conn, user_id, tasks, labels, arg).await
}

async fn load_with(
    conn: &mut Conn,
    user_id: &str,
    sql: String,
    labels: String,
    arg: &str,
) -> Result<Vec<Task>> {
    let mut tasks: Vec<Task> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .bind(arg)
        .fetch_all(&mut *conn)
        .await?;
    // A lot faster than when the database does it, with all these columns.
    tasks.sort_unstable_by(|a, b| (a.position, &a.id).cmp(&(b.position, &b.id)));
    let rows: Vec<(String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(labels))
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

/// What to include in a page of tasks. Everything is optional.
#[derive(Default)]
pub struct PageFilter {
    /// Only these projects.
    pub projects: Option<BTreeSet<String>>,
    pub section_id: Option<String>,
    pub parent_id: Option<String>,
    pub label: Option<String>,
    pub due_from: Option<String>,
    pub due_to: Option<String>,
    pub completed: bool,
    /// In the name or description.
    pub search: Option<String>,
    /// Nobody when empty.
    pub assignee_id: Option<String>,
    pub priority: Option<i64>,
    pub order: Order,
    /// Where the previous page ended, see `Order::place`.
    pub after: Option<String>,
    pub limit: usize,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Order {
    #[default]
    Created,
    #[serde(rename = "-created")]
    Newest,
    Due,
    Priority,
}

impl Order {
    /// A text to sort by, different for every task. IDs start with the time.
    fn sql(self) -> &'static str {
        match self {
            Self::Created | Self::Newest => "t.id",
            // Without a date comes last, and without a time after those with one.
            Self::Due => {
                "(COALESCE(t.due_date, '9999-99-99') || ' ' || COALESCE(t.due_time, '99:99') || ' ' || t.id)"
            }
            Self::Priority => "(CAST(t.priority AS TEXT) || ' ' || t.id)",
        }
    }

    /// The same for a task that was loaded.
    pub fn place(self, task: &Task) -> String {
        let or = |value: &Option<String>, last: &str| value.as_deref().unwrap_or(last).to_owned();
        match self {
            Self::Created | Self::Newest => task.id.clone(),
            Self::Due => {
                let (date, time) = (
                    or(&task.due_date, "9999-99-99"),
                    or(&task.due_time, "99:99"),
                );
                format!("{date} {time} {}", task.id)
            }
            Self::Priority => format!("{} {}", task.priority, task.id),
        }
    }
}

/// Load tasks by ID, which never change, so that nothing is skipped or repeated
/// when tasks are moved between loading pages. In another order, only those that
/// change in the meantime can be.
pub async fn load_page(conn: &mut Conn, user_id: &str, filter: PageFilter) -> Result<Vec<Task>> {
    let mut args = vec![];
    let mut arg = |value: String| {
        args.push(value);
        format!("${}", args.len() + 1)
    };
    let mut conditions = vec![format!(
        "t.completed_at IS {}",
        if filter.completed { "NOT NULL" } else { "NULL" }
    )];
    if let Some(ids) = filter.projects {
        let ids: Vec<_> = ids.into_iter().map(&mut arg).collect();
        // An empty list isn't valid everywhere.
        let ids = if ids.is_empty() {
            "''".to_owned()
        } else {
            ids.join(", ")
        };
        conditions.push(format!("t.project_id IN ({ids})"));
    }
    let order = filter.order.sql();
    let (compare, direction) = match filter.order {
        Order::Newest => ("<", " DESC"),
        _ => (">", ""),
    };
    let after = format!("{order} {compare} ");
    for (value, condition) in [
        (filter.section_id, "t.section_id = "),
        (filter.parent_id, "t.parent_id = "),
        (filter.due_from, "t.due_date >= "),
        (filter.due_to, "t.due_date <= "),
        (filter.after, after.as_str()),
    ] {
        if let Some(value) = value {
            conditions.push(format!("{condition}{}", arg(value)));
        }
    }
    if let Some(label) = filter.label {
        let label = arg(label);
        conditions.push(format!(
            "t.id IN (SELECT task_id FROM task_labels WHERE name = {label})"
        ));
    }
    let other_letters = (filter.search.as_ref())
        .filter(|search| !search.is_ascii())
        .map(|search| search.to_lowercase());
    if let Some(search) = filter.search {
        let text = arg(format!("%{}%", like_escape(&search.to_lowercase())));
        // SQLite only knows the lowercase of plain letters.
        let exact = arg(format!("%{}%", like_escape(&search)));
        let matches = |field: &str| {
            format!("LOWER({field}) LIKE {text} ESCAPE '!' OR {field} LIKE {exact} ESCAPE '!'")
        };
        conditions.push(format!(
            "({} OR {})",
            matches("t.content"),
            matches("t.description")
        ));
    }
    match filter.assignee_id {
        Some(nobody) if nobody.is_empty() => conditions.push("t.assignee_id IS NULL".into()),
        Some(id) => conditions.push(format!("t.assignee_id = {}", arg(id))),
        None => {}
    }
    if let Some(priority) = filter.priority {
        conditions.push(format!("t.priority = {priority}"));
    }
    let mut sql = format!(
        "SELECT {TASK_COLUMNS} {MINE} WHERE {} ORDER BY {order}{direction}",
        conditions.join(" AND ")
    );
    // The database finds too much then, so stop here instead.
    if other_letters.is_none() {
        sql += &format!(" LIMIT {}", filter.limit);
    }
    let mut query = sqlx::query_as::<_, Task>(sqlx::AssertSqlSafe(sql)).bind(user_id.to_owned());
    for value in args {
        query = query.bind(value);
    }
    let mut tasks: Vec<Task> = vec![];
    let mut rows = query.fetch(&mut *conn);
    while tasks.len() < filter.limit
        && let Some(task) = rows.try_next().await?
    {
        let has = |text: &str| {
            (other_letters.as_ref()).is_none_or(|search| text.to_lowercase().contains(search))
        };
        if has(&task.content) || has(&task.description) {
            tasks.push(task);
        }
    }
    drop(rows);
    for task in &mut tasks {
        let labels: Vec<String> =
            sqlx::query_scalar("SELECT name FROM task_labels WHERE task_id = $1")
                .bind(&task.id)
                .fetch_all(&mut *conn)
                .await?;
        task.labels = labels.into_iter().collect();
    }
    Ok(tasks)
}

/// The IDs of open tasks of user `$1` and everything below those, to use after `IN`.
/// Only looks for what is below when that was completed, as the rest is open itself.
/// Starts at what is open, as there can be many more completed ones.
const OPEN: &str = "(WITH RECURSIVE below (id) AS (
            SELECT child.id FROM project_members om CROSS JOIN tasks o CROSS JOIN tasks child
            WHERE om.user_id = $1 AND o.project_id = om.project_id AND o.completed_at IS NULL
              AND child.parent_id = o.id AND child.completed_at IS NOT NULL
            UNION SELECT child.id FROM tasks child JOIN below ON child.parent_id = below.id
         ) SELECT id FROM below
         UNION SELECT o.id FROM project_members mine
            JOIN tasks o ON o.project_id = mine.project_id AND o.completed_at IS NULL
            WHERE mine.user_id = $1)";

pub async fn load_open(conn: &mut Conn, user_id: &str) -> Result<Vec<Task>> {
    load_ids(conn, user_id, OPEN, "").await
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Mentioned {
    id: String,
    content: String,
}

/// What the address of a task has in it, before its ID.
const LINK: &str = "/today?task=";

/// Let links to tasks go to what those became, by their old ID. With a site, also
/// those to another one.
pub fn relink(text: &str, same: &HashMap<String, String>, site: Option<&str>) -> String {
    let mut result = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(LINK) {
        let (before, after) = (&rest[..at], &rest[at + LINK.len()..]);
        let end = after
            .find(|letter: char| !letter.is_ascii_alphanumeric() && !"-_".contains(letter))
            .unwrap_or(after.len());
        let start = before
            .rfind(|letter: char| letter.is_whitespace() || "()<>".contains(letter))
            .map_or(0, |at| {
                at + before[at..].chars().next().map_or(1, char::len_utf8)
            });
        let is_address = ["http://", "https://"]
            .iter()
            .any(|scheme| before[start..].starts_with(scheme));
        match same.get(&after[..end]) {
            Some(id) if is_address => {
                match site {
                    Some(site) => result.extend([&before[..start], site]),
                    None => result.push_str(before),
                }
                result.extend([LINK, id]);
            }
            _ => result.push_str(&rest[..at + LINK.len() + end]),
        }
        rest = &after[end..];
    }
    result + rest
}

/// Change the links in these tasks and their comments, see `relink`. Only in
/// the comments of `author`, if given.
pub async fn relink_all(
    conn: &mut Conn,
    ids: &[String],
    same: &HashMap<String, String>,
    site: Option<&str>,
    author: Option<&str>,
) -> Result<()> {
    if same.is_empty() {
        return Ok(());
    }
    for id in ids {
        let task: Option<(String, String)> =
            sqlx::query_as("SELECT content, description FROM tasks WHERE id = $1")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
        let Some((content, description)) = task else {
            continue;
        };
        let new = (
            relink(&content, same, site),
            relink(&description, same, site),
        );
        if new != (content, description) {
            sqlx::query("UPDATE tasks SET content = $1, description = $2 WHERE id = $3")
                .bind(new.0)
                .bind(new.1)
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
        let comments: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, content FROM comments
             WHERE task_id = $1 AND content LIKE '%/today?task=%' 
                 AND (CAST($2 AS TEXT) IS NULL OR user_id = $2)",
        )
        .bind(id)
        .bind(author)
        .fetch_all(&mut *conn)
        .await?;
        for (comment, content) in comments {
            let new = relink(&content, same, site);
            if new != content {
                sqlx::query("UPDATE comments SET content = $1 WHERE id = $2")
                    .bind(new)
                    .bind(comment)
                    .execute(&mut *conn)
                    .await?;
            }
        }
    }
    Ok(())
}

/// The completed tasks that these have a link to, as clients only know about open ones.
pub async fn mentioned(conn: &mut Conn, user_id: &str, tasks: &[Task]) -> Result<Vec<Mentioned>> {
    let mut ids = BTreeSet::new();
    for text in tasks
        .iter()
        .flat_map(|task| [&task.content, &task.description])
    {
        for (_, rest) in text
            .match_indices(LINK)
            .map(|(at, mark)| text.split_at(at + mark.len()))
        {
            let end =
                rest.find(|letter: char| !letter.is_ascii_alphanumeric() && !"-_".contains(letter));
            ids.insert(&rest[..end.unwrap_or(rest.len())]);
        }
    }
    for task in tasks {
        ids.remove(task.id.as_str());
    }
    let ids: Vec<&str> = ids.into_iter().filter(|id| !id.is_empty()).collect();
    let mut found = vec![];
    for ids in ids.chunks(500) {
        let places: Vec<String> = (2..ids.len() + 2).map(|n| format!("${n}")).collect();
        let sql = format!(
            "SELECT t.id, t.content FROM tasks t
             JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
             WHERE t.completed_at IS NOT NULL AND t.id IN ({}) ORDER BY t.id",
            places.join(", ")
        );
        let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(user_id);
        for id in ids {
            query = query.bind(*id);
        }
        found.extend(query.fetch_all(&mut *conn).await?);
    }
    Ok(found)
}

/// The tasks in one project, with those that were completed since some time.
pub async fn load_in_project(
    conn: &mut Conn,
    user_id: &str,
    project_id: &str,
    since: i64,
) -> Result<Vec<Task>> {
    let condition = format!("t.project_id = $2 AND (t.id IN {OPEN} OR t.completed_at > {since})");
    load(conn, user_id, &condition, project_id).await
}

/// Open tasks with a date up to some day, all flexible ones, and what was completed since a moment.
pub async fn load_due(
    conn: &mut Conn,
    user_id: &str,
    until: &str,
    since: i64,
) -> Result<Vec<Task>> {
    let condition = format!(
        "(t.completed_at IS NULL AND (t.due_date <= $2 OR t.recurrence LIKE '%FLEX=1%'))
         OR (t.completed_at > {since} AND t.due_date IS NOT NULL)"
    );
    load(conn, user_id, &condition, until).await
}

/// Tasks that changed since then, for other servers.
pub async fn load_changed_since(conn: &mut Conn, user_id: &str, seq: i64) -> Result<Vec<Task>> {
    let condition = format!("t.id IN (SELECT task_id FROM sync_feed WHERE seq > {seq})");
    load(conn, user_id, &condition, "").await
}

/// All tasks, including completed ones.
pub async fn load_all(conn: &mut Conn, user_id: &str) -> Result<Vec<Task>> {
    load(conn, user_id, "1 = 1", "").await
}

/// All tasks in a project, including completed ones.
pub async fn load_project(conn: &mut Conn, user_id: &str, project_id: &str) -> Result<Vec<Task>> {
    load(conn, user_id, "t.project_id = $2", project_id).await
}

/// Comments on all tasks, with the task they belong to.
pub async fn load_all_comments(conn: &mut Conn, user_id: &str) -> Result<Vec<Value>> {
    let rows: Vec<(String, Option<String>, String, i64)> = sqlx::query_as(
        "SELECT c.task_id, u.name, c.content, c.created_at FROM comments c
         JOIN tasks t ON t.id = c.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         LEFT JOIN users u ON u.id = c.user_id ORDER BY c.created_at, c.id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(task_id, user_name, content, created_at)| {
            json!({ "task_id": task_id, "user_name": user_name, "content": content, "created_at": created_at })
        })
        .collect())
}

pub async fn find(conn: &mut Conn, user_id: &str, id: &str) -> Result<Task> {
    load(conn, user_id, "t.id = $2", id)
        .await?
        .pop()
        .ok_or_else(Error::not_found)
}

/// All tasks that changed in this transaction and still exist, see `changes`.
pub async fn load_changed(conn: &mut Conn) -> Result<HashMap<String, Task>> {
    let tasks: Vec<Task> = sqlx::query_as(
        "SELECT t.*, (SELECT COUNT(*) FROM comments c WHERE c.task_id = t.id) AS comment_count,
            (SELECT MAX(d.at) FROM (
                SELECT completed_at AS at FROM completions WHERE task_id = t.id
                UNION ALL SELECT completed_at FROM guest_completions WHERE task_id = t.id
             ) d) AS last_done_at
         FROM tasks t WHERE t.id IN (SELECT task_id FROM task_changes)",
    )
    .fetch_all(&mut *conn)
    .await?;
    let labels: Vec<(String, String)> = sqlx::query_as(
        "SELECT task_id, name FROM task_labels
         WHERE task_id IN (SELECT task_id FROM task_changes)",
    )
    .fetch_all(conn)
    .await?;
    let mut tasks: HashMap<_, _> = tasks.into_iter().map(|t| (t.id.clone(), t)).collect();
    for (id, name) in labels {
        if let Some(task) = tasks.get_mut(&id) {
            task.labels.insert(name);
        }
    }
    Ok(tasks)
}

/// Distinguish a missing field from an explicit null.
pub fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TaskInput {
    /// Only used when creating a task, see `client_id`.
    pub id: Option<String>,
    /// When the task was created, in case that was offline.
    pub at: Option<i64>,
    pub content: Option<String>,
    pub description: Option<String>,
    pub priority: Option<i64>,
    pub project_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    pub section_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub parent_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub due_date: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub due_time: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub recurrence: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub assignee_id: Option<Option<String>>,
    pub turns: Option<Vec<String>>,
    pub labels: Option<Vec<String>>,
    #[serde(deserialize_with = "nullable")]
    pub wait_until: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    pub waits_for: Option<Option<String>>,
}

pub const MAX_CONTENT: usize = 2000;

pub fn parse_date(date: &str) -> Result<NaiveDate> {
    // Chrono accepts missing zeros, but we compare dates as text.
    NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        // Which goes wrong with more or less than four digits for the year too.
        .filter(|parsed| date.len() == 10 && parsed.format("%Y-%m-%d").to_string() == date)
        .ok_or_else(|| Error::bad("Invalid date"))
}

pub fn check_time(time: &str) -> Result<()> {
    NaiveTime::parse_from_str(time, "%H:%M")
        .ok()
        .filter(|parsed| parsed.format("%H:%M").to_string() == time)
        .map(|_| ())
        .ok_or_else(|| Error::bad("Invalid time"))
}

impl TaskInput {
    /// Leave out who can't take turns in this project anymore, as a new task can
    /// arrive long after it was made.
    pub async fn check_turns(&mut self, conn: &mut Conn, project_id: &str) -> Result<()> {
        if let Some(ids) = self.turns.take() {
            let mut turns = Turns(ids);
            turns.retain(&projects::member_ids(conn, project_id).await?);
            self.turns = Some(turns.0);
        }
        Ok(())
    }

    /// Apply this input to a task, validating the result.
    pub async fn apply(self, conn: &mut Conn, user_id: &str, task: &mut Task) -> Result<()> {
        if let Some(content) = self.content {
            task.content = clean_text(&content, "Task name", MAX_CONTENT)?;
        }
        if let Some(description) = self.description {
            if description.chars().count() > 20_000 {
                return Err(Error::bad("Description is too long"));
            }
            task.description = description.trim().replace('\0', "");
        }
        if let Some(priority) = self.priority {
            if !(1..=4).contains(&priority) {
                return Err(Error::bad("Priority must be between 1 and 4"));
            }
            task.priority = priority;
        }
        if let Some(labels) = self.labels {
            if labels.len() > 100 {
                return Err(Error::bad("A task can have at most 100 labels"));
            }
            task.labels = labels
                .iter()
                .map(|label| clean_label(label))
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
        let old_project = task.project_id.clone();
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
            if let Some(parent_id) = &parent_id {
                // First, as the rest would tell about tasks of others.
                find(conn, user_id, parent_id).await?;
                check_nesting(conn, &task.id, parent_id).await?;
            }
            task.parent_id = parent_id;
        }
        if let Some(parent_id) = &task.parent_id {
            let parent = find(conn, user_id, parent_id).await?;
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
        if let Some(ids) = self.turns {
            task.turns = turns::check(conn, &task.project_id, ids).await?;
            // Someone has to start.
            let taking_part = |id: &String| task.turns.0.contains(id);
            if !task.turns.0.is_empty() && !task.assignee_id.as_ref().is_some_and(taking_part) {
                task.assignee_id = task.turns.0.first().cloned();
            }
        } else if task.project_id != old_project && !task.turns.0.is_empty() {
            let members = projects::member_ids(conn, &task.project_id).await?;
            task.turns.retain(&members);
        }

        if let Some(date) = self.wait_until {
            task.wait_until = date;
        }
        if let Some(date) = &task.wait_until {
            parse_date(date)?;
        }
        let explicit_wait = self.waits_for.is_some();
        let waited_for = task.waits_for.clone();
        if let Some(waits_for) = self.waits_for {
            task.waits_for = waits_for;
        }
        let former: Option<String> =
            sqlx::query_scalar("SELECT waited_for FROM tasks WHERE id = $1")
                .bind(&task.id)
                .fetch_optional(&mut *conn)
                .await?
                .flatten();
        if explicit_wait && waited_for.is_some() && task.waits_for != waited_for {
            sqlx::query("UPDATE tasks SET waited_for = $1 WHERE id = $2")
                .bind(&waited_for)
                .bind(&task.id)
                .execute(&mut *conn)
                .await?;
        }
        if let Some(other) = &task.waits_for {
            // Being gone is as good as done. Someone else may have chosen one that
            // this user can't see, which stays, and can be put back.
            let known = task.waits_for == waited_for
                || task.waits_for == former
                || find(conn, user_id, other).await.is_ok();
            let parent_id = task.parent_id.as_deref();
            let problem = match known {
                true => waiting::problem(conn, &task.id, parent_id, other).await?,
                false => Some("There is no such task to wait for"),
            };
            match problem {
                Some(problem) if known && explicit_wait => return Err(Error::bad(problem)),
                Some(_) => task.waits_for = None,
                None => {}
            }
        }
        Ok(())
    }
}

/// Write all mutable fields, and keep subtasks next to their parent.
pub async fn save(conn: &mut Conn, task: &Task) -> Result<()> {
    sqlx::query(
        "UPDATE tasks SET project_id = $1, section_id = $2, parent_id = $3, content = $4,
            description = $5, priority = $6, due_date = $7, due_time = $8, recurrence = $9,
            assignee_id = $10, turns = $11, wait_until = $12, waits_for = $13
         WHERE id = $14",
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
    .bind(task.turns.text())
    .bind(&task.wait_until)
    .bind(&task.waits_for)
    .bind(&task.id)
    .execute(&mut *conn)
    .await?;
    let sql = format!(
        "UPDATE tasks SET project_id = $1, section_id = $2 WHERE id IN {}",
        tree("$3")
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&task.project_id)
        .bind(&task.section_id)
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    let sql = format!(
        "UPDATE tasks SET assignee_id = NULL WHERE assignee_id NOT IN
            (SELECT user_id FROM project_members WHERE project_id = $1) AND id IN {}",
        tree("$2")
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&task.project_id)
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    turns::after_move(conn, &task.id, &task.project_id).await?;
    waiting::after_move(conn, &task.id).await?;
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

pub async fn insert(conn: &mut Conn, task: &Task) -> Result<()> {
    sqlx::query(
        "INSERT INTO tasks (id, project_id, section_id, parent_id, content, description, priority,
            due_date, due_time, recurrence, assignee_id, created_by, position, created_at, completed_at,
            turns, wait_until, waits_for, guest_name)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19)",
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
    .bind(task.completed_at)
    .bind(task.turns.text())
    .bind(&task.wait_until)
    .bind(&task.waits_for)
    .bind(&task.guest_name)
    .execute(&mut *conn)
    .await?;
    save_labels(conn, task).await
}

/// Add a new task at the end of its project.
pub async fn append(conn: &mut Conn, task: &mut Task) -> Result<()> {
    task.position = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position), 0) + 1 FROM tasks WHERE project_id = $1",
    )
    .bind(&task.project_id)
    .fetch_one(&mut *conn)
    .await?;
    insert(conn, task).await?;
    reopen_above(conn, &task.id).await
}

pub async fn create(
    State(app): State<App>,
    user: User,
    Json(mut input): Json<TaskInput>,
) -> Result<Json<Task>> {
    let mut tx = app.write().await?;
    if input.content.is_none() {
        return Err(Error::bad("Task name can't be empty"));
    }
    let id = client_id(input.id.take())?;
    if id_taken(&mut tx, "tasks", &id).await? {
        return Ok(Json(find(&mut tx, &user.id, &id).await?));
    }
    // It arrived before, and was deleted since. Don't bring it back.
    if let Some((_, deleted)) = find_deleted(&mut tx, &user.id, &id).await? {
        return deleted
            .tasks
            .into_iter()
            .next()
            .map(Json)
            .ok_or_else(Error::not_found);
    }
    // Or in the trash of someone else, who may want it back.
    if id_taken(&mut tx, "deleted_tasks", &id).await? {
        return Err(Error::conflict("This ID is in use"));
    }
    // Default to the inbox. A parent decides the project by itself.
    let project_id = match input.project_id.take() {
        Some(id) => id,
        None => inbox_id(&mut tx, &user.id).await?,
    };
    let mut task = Task::new(id, project_id, &user.id);
    task.created_at = happened(input.at);
    input.check_turns(&mut tx, &task.project_id).await?;
    input.apply(&mut tx, &user.id, &mut task).await?;
    app.require_room(&mut tx, &task.project_id, 1).await?;
    append(&mut tx, &mut task).await?;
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
    let mut tx = app.write().await?;
    let mut task = find(&mut tx, &user.id, &id).await?;
    let old_project = task.project_id.clone();
    // The task itself is still there, unlike what "not found" says.
    if let Some(id) = &input.project_id
        && *id != old_project
        && require_member(&mut tx, &user.id, id).await.is_err()
    {
        return Err(Error::bad("that project is gone"));
    }
    input.apply(&mut tx, &user.id, &mut task).await?;
    // Restoring from the trash isn't limited, that would lose the task.
    if old_project != task.project_id && task.completed_at.is_none() {
        let adding = open_in(&mut tx, &task.id).await?;
        app.require_room(&mut tx, &task.project_id, adding).await?;
    }
    save(&mut tx, &task).await?;
    if task.completed_at.is_none() {
        reopen_above(&mut tx, &task.id).await?;
    }
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    if old_project != task.project_id {
        app.notify_project(&old_project).await?;
    }
    Ok(Json(task))
}

pub fn clean_label(label: &str) -> Result<String> {
    let label = clean_text(label.trim_start_matches('@'), "Label", 60)?;
    Ok(label.split_whitespace().collect::<Vec<_>>().join("-"))
}

/// What was deleted with a task, to be able to restore it.
#[derive(Serialize, Deserialize)]
pub struct Deleted {
    /// The task itself, followed by everything below it. Parents come first.
    pub tasks: Vec<Task>,
    comments: Vec<DeletedComment>,
    /// Links to statistics, by ID and the ID of the task.
    completions: Vec<(String, String)>,
    #[serde(default)]
    guest_completions: Vec<(String, String)>,
    /// Other tasks that waited for one of these, and for which.
    #[serde(default)]
    waiting: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize, sqlx::FromRow)]
pub struct DeletedComment {
    id: String,
    task_id: String,
    user_id: Option<String>,
    content: String,
    created_at: i64,
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let task = find(&mut tx, &user.id, &id).await?;
    let project_id = task.project_id.clone();
    move_to_trash(&mut tx, &user.id, task).await?;
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete all tasks in a section.
pub async fn delete_in_section(conn: &mut Conn, user_id: &str, section_id: &str) -> Result<()> {
    let within = "t.section_id = $2 AND t.parent_id IS NULL";
    for task in load(conn, user_id, within, section_id).await? {
        move_to_trash(conn, user_id, task).await?;
    }
    Ok(())
}

pub async fn move_to_trash(conn: &mut Conn, user_id: &str, task: Task) -> Result<()> {
    let id = task.id.clone();
    let project_id = task.project_id.clone();
    let mut tasks = vec![task];
    let mut left = load_ids(conn, user_id, &tree("$2"), &id).await?;
    let mut index = 0;
    while let Some(parent) = tasks.get(index) {
        let is_child = |task: &mut Task| task.parent_id.as_ref() == Some(&parent.id);
        let children: Vec<_> = left.extract_if(.., is_child).collect();
        tasks.extend(children);
        index += 1;
    }
    let within = format!("task_id IN {}", tree("$1"));
    let sql =
        format!("SELECT id, task_id, user_id, content, created_at FROM comments WHERE {within}");
    let comments = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_all(&mut *conn)
        .await?;
    let sql = format!("SELECT id, task_id FROM completions WHERE {within}");
    let completions = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_all(&mut *conn)
        .await?;
    let sql = format!("SELECT id, task_id FROM guest_completions WHERE {within}");
    let guest_completions = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .fetch_all(&mut *conn)
        .await?;
    let deleted = Deleted {
        tasks,
        comments,
        completions,
        guest_completions,
        waiting: waiting::outside(conn, &id).await?,
    };
    sqlx::query("DELETE FROM deleted_tasks WHERE id = $1")
        .bind(&id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO deleted_tasks (id, project_id, data, deleted_at) VALUES ($1, $2, $3, $4)",
    )
    .bind(&id)
    .bind(&project_id)
    .bind(json!(deleted).to_string())
    .bind(now())
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM tasks WHERE id = $1")
        .bind(&id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Find something in the trash, along with the project it was in.
pub async fn find_deleted(
    conn: &mut Conn,
    user_id: &str,
    id: &str,
) -> Result<Option<(String, Deleted)>> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT d.project_id, d.data FROM deleted_tasks d
         JOIN project_members m ON m.project_id = d.project_id AND m.user_id = $1
         WHERE d.id = $2",
    )
    .bind(user_id)
    .bind(id)
    .fetch_optional(conn)
    .await?;
    let Some((project_id, data)) = row else {
        return Ok(None);
    };
    let deleted = serde_json::from_str(&data).context("invalid deleted task")?;
    Ok(Some((project_id, deleted)))
}

/// Bring a task back from the trash. What it refers to may be gone by now, or
/// be somewhere else.
pub async fn restore(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    crate::changes::set_brings_back();
    let mut tx = app.write().await?;
    let Some((mut project_id, deleted)) = find_deleted(&mut tx, &user.id, &id).await? else {
        // Restored already, when this request is sent twice.
        find(&mut tx, &user.id, &id).await?;
        return Ok(StatusCode::NO_CONTENT);
    };
    let Some(top) = deleted.tasks.first() else {
        return Err(Error::not_found());
    };
    let is_open = top.completed_at.is_none();
    let mut parent_id = top.parent_id.clone();
    let mut section_id = top.section_id.clone();
    if let Some(parent) = &parent_id {
        let levels = ids_above(&mut tx, parent).await?.len() + levels(&deleted.tasks);
        match find(&mut tx, &user.id, parent).await {
            Ok(parent) if levels <= MAX_LEVELS => {
                project_id = parent.project_id;
                section_id = parent.section_id;
            }
            _ => parent_id = None,
        }
    }
    // Someone who knew an ID can have used it for something of their own since.
    if let Some(section) = &section_id {
        let count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM sections WHERE id = $1 AND project_id = $2")
                .bind(section)
                .bind(&project_id)
                .fetch_one(&mut *tx)
                .await?;
        section_id = section_id.filter(|_| count > 0);
    }
    let mut renamed = HashMap::new();
    for task in &deleted.tasks {
        let project: Option<String> =
            sqlx::query_scalar("SELECT project_id FROM tasks WHERE id = $1")
                .bind(&task.id)
                .fetch_optional(&mut *tx)
                .await?;
        if project.is_some_and(|other| other != project_id) {
            renamed.insert(task.id.clone(), new_id());
        }
    }
    let rename = |id: String| renamed.get(&id).cloned().unwrap_or(id);
    let top_id = rename(id.clone());
    let mut waits: Vec<_> = (deleted.waiting.into_iter())
        .map(|(task, other)| (rename(task), rename(other)))
        .collect();
    for mut task in deleted.tasks {
        task.id = rename(task.id);
        task.parent_id = task.parent_id.map(rename);
        task.waits_for = task.waits_for.map(rename);
        // Subtasks may have been added again while this one was gone.
        if id_taken(&mut tx, "tasks", &task.id).await? {
            continue;
        }
        if task.id == top_id {
            task.parent_id = parent_id.clone();
        }
        task.project_id = project_id.clone();
        task.section_id = section_id.clone();
        keep_existing(&mut tx, "tasks", &mut task.parent_id).await?;
        keep_existing(&mut tx, "users", &mut task.created_by).await?;
        if let Some(assignee) = &task.assignee_id
            && require_member(&mut tx, assignee, &project_id)
                .await
                .is_err()
        {
            task.assignee_id = None;
        }
        let members = projects::member_ids(&mut tx, &project_id).await?;
        task.turns.retain(&members);
        // Once all of them are back.
        waits.extend(task.waits_for.take().map(|other| (task.id.clone(), other)));
        insert(&mut tx, &task).await?;
    }
    waiting::wait_again(&mut tx, None, &waits).await?;
    wait_in_trash(&mut tx, &id, &waits).await?;
    if is_open {
        reopen_above(&mut tx, &top_id).await?;
    }
    for mut comment in deleted.comments {
        if id_taken(&mut tx, "comments", &comment.id).await? {
            continue;
        }
        keep_existing(&mut tx, "users", &mut comment.user_id).await?;
        sqlx::query(
            "INSERT INTO comments (id, task_id, user_id, content, created_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(comment.id)
        .bind(rename(comment.task_id))
        .bind(comment.user_id)
        .bind(comment.content)
        .bind(comment.created_at)
        .execute(&mut *tx)
        .await?;
    }
    for (sql, completions) in [
        (
            "UPDATE completions SET task_id = $1 WHERE id = $2",
            deleted.completions,
        ),
        (
            "UPDATE guest_completions SET task_id = $1 WHERE id = $2",
            deleted.guest_completions,
        ),
    ] {
        for (completion, task) in completions {
            sqlx::query(sql)
                .bind(rename(task))
                .bind(completion)
                .execute(&mut *tx)
                .await?;
        }
    }
    sqlx::query("DELETE FROM deleted_tasks WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Tasks that waited for each other may all be in the trash. Remember that for
/// when the other one comes back too.
async fn wait_in_trash(conn: &mut Conn, id: &str, waits: &[(String, String)]) -> Result<()> {
    let mut gone = HashSet::new();
    for pair in waits {
        for missing in [&pair.0, &pair.1] {
            if gone.contains(missing) || id_taken(conn, "tasks", missing).await? {
                continue;
            }
            let row: Option<(String, String)> = sqlx::query_as(
                "SELECT id, data FROM deleted_tasks
                 WHERE project_id = (SELECT project_id FROM deleted_tasks WHERE id = $1)
                 AND id <> $1 AND data LIKE '%\"id\":\"' || CAST($2 AS TEXT) || '\"%'",
            )
            .bind(id)
            .bind(missing)
            .fetch_optional(&mut *conn)
            .await?;
            let Some((row, data)) = row else {
                gone.insert(missing);
                continue;
            };
            let mut deleted: Deleted =
                serde_json::from_str(&data).context("invalid deleted task")?;
            if deleted.waiting.contains(pair) {
                continue;
            }
            deleted.waiting.push(pair.clone());
            sqlx::query("UPDATE deleted_tasks SET data = $1 WHERE id = $2")
                .bind(json!(deleted).to_string())
                .bind(row)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Clear a reference when it points to something that no longer exists.
async fn keep_existing(
    conn: &mut Conn,
    table: &'static str,
    id: &mut Option<String>,
) -> Result<()> {
    if let Some(value) = id
        && !id_taken(conn, table, value).await?
    {
        *id = None;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct Complete {
    /// Today in the timezone of the user.
    pub today: String,
    /// The date that is being completed. Prevents skipping an occurrence of a
    /// recurring task when it was completed by someone else in the meantime,
    /// or when a request is sent again.
    pub due_date: Option<String>,
    /// When the task was completed, in case that was offline.
    pub at: Option<i64>,
    /// Takes back that it was reopened, so a repeating task is done again instead
    /// of moving on.
    #[serde(default)]
    pub again: bool,
}

impl Task {
    /// Without what makes it move on when it's completed.
    pub fn for_good(self) -> Self {
        Self {
            recurrence: None,
            ..self
        }
    }
}

/// Remember that a task was completed, for statistics.
pub async fn insert_completion(conn: &mut Conn, user_id: &str, task: &Task, at: i64) -> Result<()> {
    insert_completion_after(conn, user_id, task, at, None).await
}

/// Also remember how a repeating task was before it moved on.
pub async fn insert_completion_after(
    conn: &mut Conn,
    user_id: &str,
    task: &Task,
    at: i64,
    before: Option<&ReopenDetails>,
) -> Result<()> {
    let before = before.map(serde_json::to_string).transpose()?;
    sqlx::query(
        "INSERT INTO completions (id, user_id, task_id, project_id, due_date, completed_at, before)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(new_id())
    .bind(user_id)
    .bind(&task.id)
    .bind(&task.project_id)
    .bind(&task.due_date)
    .bind(at)
    .bind(before)
    .execute(conn)
    .await?;
    Ok(())
}

/// Complete a task along with its subtasks. A recurring task moves on to its
/// next occurrence instead, with its subtasks reset. Returns the date of that.
pub async fn finish(
    conn: &mut Conn,
    task: &Task,
    today: NaiveDate,
    at: i64,
) -> Result<Option<String>> {
    let mut recurrence = task.recurrence.clone();
    let next = match (&mut recurrence, &task.due_date) {
        (Some(text), Some(due)) => Rule::parse(text).and_then(|rule| {
            let due = parse_date(due).ok()?;
            let next = rule.next(due, today)?;
            if let Some(day) = rule.day_to_keep(due, next) {
                *text += &format!(";BYMONTHDAY={day}");
            }
            Some(next)
        }),
        _ => None,
    };
    let next = next.map(|date| date.format("%Y-%m-%d").to_string());
    if let Some(next) = &next {
        let active = projects::active_member_ids(conn, &task.project_id).await?;
        let assignee = task.turns.after(task.assignee_id.as_deref(), &active);
        let due = task.due_date.as_deref().unwrap_or_default();
        let wait_until = waiting::moved_along(task.wait_until.as_deref(), due, next);
        sqlx::query(
            "UPDATE tasks SET due_date = $1, assignee_id = $2, wait_until = $3, recurrence = $4
             WHERE id = $5",
        )
        .bind(next)
        .bind(assignee.or(task.assignee_id.as_ref()))
        .bind(wait_until)
        .bind(recurrence)
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
        waiting::release(conn, &task.id).await?;
        let sql = format!(
            "UPDATE tasks SET completed_at = NULL WHERE id IN {}",
            tree("$1")
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&task.id)
            .execute(&mut *conn)
            .await?;
    } else {
        let sql = format!(
            "UPDATE tasks SET completed_at = $1 WHERE id IN {} AND completed_at IS NULL",
            tree("$2")
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(at)
            .bind(&task.id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(next)
}

pub async fn complete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<Complete>,
) -> Result<StatusCode> {
    let today = parse_date(&input.today)?;
    let mut tx = app.write().await?;
    let task = find(&mut tx, &user.id, &id).await?;
    let other_occurrence =
        task.recurrence.is_some() && input.due_date.is_some() && input.due_date != task.due_date;
    if task.completed_at.is_none() && other_occurrence {
        // Someone may have done it already, or this was sent twice.
        let done: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM completions WHERE task_id = $1 AND due_date = $2)
                + (SELECT COUNT(*) FROM guest_completions WHERE task_id = $1 AND due_date = $2)",
        )
        .bind(&id)
        .bind(&input.due_date)
        .fetch_one(&mut *tx)
        .await?;
        if done == 0 {
            return Err(Error::conflict(
                "its date was changed in the meantime, so it's still open",
            ));
        }
    }
    if task.completed_at.is_some() || other_occurrence {
        return Ok(StatusCode::NO_CONTENT);
    }
    let (task, at) = if input.again {
        (task.for_good(), happened_ever(input.at))
    } else {
        (task, happened(input.at))
    };
    let before = before_moving_on(&mut tx, &task).await?;
    let next = finish(&mut tx, &task, today, at).await?;
    // Subtasks that were completed along with it don't count separately.
    let before = next.is_some().then_some(&before);
    insert_completion_after(&mut tx, &user.id, &task, at, before).await?;
    tx.commit().await?;
    app.notify_project(&task.project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Reopen {
    /// Go back to this occurrence of a recurring task, which has moved on.
    pub due_date: Option<String>,
    /// Only when this user completed it, to undo that. Someone else may have done
    /// it for real in the meantime.
    #[serde(default)]
    pub own: bool,
}

/// What it takes to go back to an earlier occurrence.
#[derive(Default, Serialize, Deserialize)]
pub struct ReopenDetails {
    /// Subtasks that were done in that occurrence.
    #[serde(default)]
    pub done: Vec<Done>,
    /// Whose turn it was, for tasks that people take turns with.
    pub assignee_id: Option<String>,
    /// Until when that occurrence waited.
    pub wait_until: Option<String>,
    /// Tasks that waited for it, and for which task exactly.
    #[serde(default)]
    pub released: Vec<(String, String)>,
}

#[derive(Serialize, Deserialize)]
pub struct Done {
    pub id: String,
    pub completed_at: i64,
}

/// Complete subtasks again, that were reopened when their task moved on.
async fn finish_again(conn: &mut Conn, id: &str, done: &[Done]) -> Result<()> {
    if done.is_empty() {
        return Ok(());
    }
    let sql = format!(
        "SELECT id FROM tasks WHERE completed_at IS NULL AND id <> $1 AND id IN {}",
        tree("$1")
    );
    let open: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    let mut open: HashSet<String> = open.into_iter().collect();
    // Each of them once, as the list can be long and repeat itself.
    for done in done {
        if open.remove(&done.id) {
            sqlx::query("UPDATE tasks SET completed_at = $1 WHERE id = $2")
                .bind(happened(Some(done.completed_at)))
                .bind(&done.id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// What to remember for `go_back`, before a repeating task moves on.
pub async fn before_moving_on(conn: &mut Conn, task: &Task) -> Result<ReopenDetails> {
    Ok(ReopenDetails {
        done: done_below(conn, &task.id).await?,
        assignee_id: task.assignee_id.clone(),
        wait_until: task.wait_until.clone(),
        released: waiting::outside(conn, &task.id).await?,
    })
}

/// Take a repeating task back to an earlier date, after it moved on. With a user
/// when the details are from outside.
pub async fn go_back(
    conn: &mut Conn,
    user_id: Option<&str>,
    task: &Task,
    due_date: &str,
    details: ReopenDetails,
) -> Result<()> {
    let wait_until = match details.wait_until {
        Some(date) => Some(parse_date(&date)?.format("%Y-%m-%d").to_string()),
        None => {
            let current = task.due_date.as_deref().unwrap_or_default();
            waiting::moved_along(task.wait_until.as_deref(), current, due_date)
        }
    };
    let mut assignee = task.assignee_id.clone();
    if let Some(id) = details.assignee_id
        && !task.turns.0.is_empty()
        && require_member(conn, &id, &task.project_id).await.is_ok()
    {
        assignee = Some(id);
    }
    sqlx::query("UPDATE tasks SET due_date = $1, wait_until = $2, assignee_id = $3 WHERE id = $4")
        .bind(due_date)
        .bind(wait_until)
        .bind(assignee)
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    waiting::wait_again(conn, user_id, &details.released).await?;
    // Moving on reopened its subtasks.
    finish_again(conn, &task.id, &details.done).await?;
    Ok(())
}

/// Reopen a completed task, with the subtasks that were completed along with it.
pub async fn unfinish(conn: &mut Conn, task: &Task) -> Result<()> {
    let sql = format!(
        "DELETE FROM completions WHERE task_id IN {} AND completed_at =
            (SELECT t.completed_at FROM tasks t WHERE t.id = completions.task_id)",
        path("$1")
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    reopen_above(conn, &task.id).await?;
    let sql = format!(
        "UPDATE tasks SET completed_at = NULL WHERE completed_at = $1 AND id IN {}",
        tree("$2")
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(task.completed_at)
        .bind(&task.id)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Subtasks that are done, at any level.
async fn done_below(conn: &mut Conn, id: &str) -> Result<Vec<Done>> {
    let sql = format!(
        "SELECT id, completed_at FROM tasks WHERE completed_at IS NOT NULL AND id <> $1 AND id IN {}",
        tree("$1")
    );
    let rows: Vec<(String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(conn)
        .await?;
    let done = rows.into_iter();
    Ok(done
        .map(|(id, completed_at)| Done { id, completed_at })
        .collect())
}

/// Undo a completion, including subtasks that were completed along with it.
pub async fn reopen(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Query(input): Query<Reopen>,
    body: Option<Json<ReopenDetails>>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let task = find(&mut tx, &user.id, &id).await?;
    if input.own {
        let by: Option<String> = sqlx::query_scalar(
            "SELECT user_id FROM completions
             WHERE task_id = $1 AND (completed_at = $2 OR due_date = $3)
             ORDER BY completed_at DESC LIMIT 1",
        )
        .bind(&id)
        .bind(task.completed_at)
        .bind(&input.due_date)
        .fetch_optional(&mut *tx)
        .await?
        .flatten();
        // Nor by a guest, or along with the task that it's part of.
        if by.as_ref() != Some(&user.id) {
            return Ok(StatusCode::NO_CONTENT);
        }
    }
    if let (Some(due_date), None) = (&input.due_date, task.completed_at) {
        // Only the last one, as someone else may have done the same date before.
        let completion: Option<(String, Option<String>, i64)> = sqlx::query_as(
            "SELECT id, before, completed_at FROM completions
             WHERE task_id = $1 AND due_date = $2
             ORDER BY completed_at DESC LIMIT 1",
        )
        .bind(&id)
        .bind(due_date)
        .fetch_optional(&mut *tx)
        .await?;
        let Some((completion, before, at)) = completion else {
            return Ok(StatusCode::NO_CONTENT);
        };
        sqlx::query("DELETE FROM completions WHERE id = $1")
            .bind(completion)
            .execute(&mut *tx)
            .await?;
        // Someone may have completed the next one since, which stays done. That one can
        // have an earlier date, such as when the date was changed in between.
        let later: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM completions WHERE task_id = $1 AND completed_at > $2)
                + (SELECT COUNT(*) FROM guest_completions WHERE task_id = $1 AND completed_at > $2)",
        )
        .bind(&id)
        .bind(at)
        .fetch_one(&mut *tx)
        .await?;
        if task.recurrence.is_some() && later == 0 {
            let before: ReopenDetails = match before {
                Some(before) => serde_json::from_str(&before)?,
                None => ReopenDetails::default(),
            };
            let released = before.released.clone();
            let details = body.map_or(before, |Json(body)| body);
            go_back(&mut tx, Some(&user.id), &task, due_date, details).await?;
            // Also in projects that this user isn't in.
            waiting::wait_again(&mut tx, None, &released).await?;
        }
        tx.commit().await?;
        app.notify_project(&task.project_id).await?;
        return Ok(StatusCode::NO_CONTENT);
    }
    unfinish(&mut tx, &task).await?;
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
    let mut tx = app.write().await?;
    // Which of these exist, as the order may be outdated.
    let mut known: Vec<(String, String, i64)> = vec![];
    for ids in input.ids.chunks(500) {
        let args: Vec<_> = (2..ids.len() + 2).map(|n| format!("${n}")).collect();
        let sql = format!(
            "SELECT t.id, t.project_id, t.position FROM tasks t
             JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
             WHERE t.id IN ({})",
            args.join(", ")
        );
        let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(&user.id);
        for id in ids {
            query = query.bind(id);
        }
        known.extend(query.fetch_all(&mut *tx).await?);
    }
    let known: HashMap<&str, (&str, i64)> = known
        .iter()
        .map(|(id, project_id, position)| (id.as_str(), (project_id.as_str(), *position)))
        .collect();
    let mut touched = BTreeSet::new();
    let mut moved = vec![];
    let mut seen = HashSet::new();
    for (position, id) in input.ids.iter().enumerate() {
        // Others would have to wait while it's done over and over.
        if !seen.insert(id) {
            continue;
        }
        let Some(&(project_id, current)) = known.get(id.as_str()) else {
            continue;
        };
        touched.insert(project_id.to_owned());
        if let Some(target) = &input.target {
            if target.task_id == *id {
                let mut task = find(&mut tx, &user.id, id).await?;
                let input = TaskInput {
                    project_id: Some(target.project_id.clone()),
                    section_id: Some(target.section_id.clone()),
                    ..Default::default()
                };
                input.apply(&mut tx, &user.id, &mut task).await?;
                if project_id != task.project_id && task.completed_at.is_none() {
                    let adding = open_in(&mut tx, &task.id).await?;
                    app.require_room(&mut tx, &task.project_id, adding).await?;
                }
                save(&mut tx, &task).await?;
                touched.insert(target.project_id.clone());
            } else if project_id != target.project_id {
                continue;
            }
        }
        if current == position as i64 {
            continue;
        }
        moved.push((position, id));
    }
    // At once, as others wait for this and a list can be long.
    for moved in moved.chunks(500) {
        let rows = moved.iter().zip(1..);
        let rows: Vec<_> = rows
            .map(|((position, _), n)| format!("(${n}, {position})"))
            .collect();
        // Both databases call the columns this.
        let sql = format!(
            "UPDATE tasks SET position = v.column2 FROM (VALUES {}) AS v WHERE tasks.id = v.column1",
            rows.join(", ")
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
        for (_, id) in moved {
            query = query.bind(*id);
        }
        query.execute(&mut *tx).await?;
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
    /// Only tasks with these words in their name or description.
    search: Option<String>,
    limit: Option<i64>,
}

/// The most recently completed tasks, 200 of them by default.
pub async fn completed(
    State(app): State<App>,
    user: User,
    Query(query): Query<Completed>,
) -> Result<Json<Vec<Task>>> {
    let limit = query.limit.unwrap_or(200).clamp(1, 10_000);
    let search = fold(&query.search.unwrap_or_default());
    let words: Vec<_> = search.split_whitespace().collect();
    // Databases can't compare without accents, so that happens here, one by one
    // as there can be many.
    let most = if words.is_empty() { limit } else { i64::MAX };
    let sql = format!(
        "SELECT {TASK_COLUMNS} {MINE} WHERE t.completed_at IS NOT NULL AND ($2 = '' OR t.project_id = $2)
         ORDER BY t.completed_at DESC, t.id LIMIT {most}"
    );
    let found = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user.id)
        .bind(query.project_id.unwrap_or_default())
        .fetch(&app.db);
    let mut found = std::pin::pin!(found);
    let mut tasks: Vec<Task> = vec![];
    while tasks.len() < limit as usize {
        let Some(task): Option<Task> = found.try_next().await? else {
            break;
        };
        let text = if words.is_empty() {
            String::new()
        } else {
            let name = crate::notify::plain_name(&task.content);
            fold(&format!("{name}\n{}", task.description))
        };
        if words.iter().all(|word| text.contains(word)) {
            tasks.push(task);
        }
    }
    Ok(Json(tasks))
}

/// Text to find literally in a `LIKE` pattern, with `!` as the escape character.
fn like_escape(text: &str) -> String {
    let text = text.replace('!', "!!").replace('%', "!%");
    // Databases may only know the upper case of plain letters. The other ones
    // match anything here, and are compared after.
    text.replace('_', "!_")
        .replace(|letter: char| !letter.is_ascii(), "_")
}

/// Text without accents and capitals, to search in.
fn fold(text: &str) -> String {
    use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
    let letters = text.nfd().filter(|letter| !is_combining_mark(*letter));
    letters.collect::<String>().to_lowercase()
}

/// A single task, which may be completed.
pub async fn get(State(app): State<App>, user: User, Path(id): Path<String>) -> Result<Json<Task>> {
    let mut tx = app.db.begin().await?;
    Ok(Json(find(&mut tx, &user.id, &id).await?))
}

/// The comments on all open tasks and what is below those, by task.
pub async fn all_comments(
    State(app): State<App>,
    user: User,
) -> Result<Json<HashMap<String, Vec<Comment>>>> {
    let mut tx = app.db.begin().await?;
    let sql = format!(
        "SELECT c.task_id, c.id, c.user_id, u.name AS user_name, c.content, c.created_at
         FROM comments c LEFT JOIN users u ON u.id = c.user_id
         WHERE c.task_id IN {OPEN} ORDER BY c.created_at, c.id"
    );
    let rows: Vec<TaskComment> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&user.id)
        .fetch_all(&mut *tx)
        .await?;
    let mut comments: HashMap<String, Vec<Comment>> = HashMap::new();
    for row in rows {
        comments.entry(row.task_id).or_default().push(row.comment);
    }
    Ok(Json(comments))
}

#[derive(sqlx::FromRow)]
struct TaskComment {
    task_id: String,
    #[sqlx(flatten)]
    comment: Comment,
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Comment {
    pub id: String,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub content: String,
    pub created_at: i64,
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
    pub id: Option<String>,
    pub at: Option<i64>,
    pub content: String,
}

pub async fn create_comment(
    State(app): State<App>,
    user: User,
    Path(task_id): Path<String>,
    Json(input): Json<CommentInput>,
) -> Result<Json<Value>> {
    let content = clean_text(&input.content, "Comment", 20_000)?;
    let mut tx = app.write().await?;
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

/// Change one of your own comments.
pub async fn update_comment(app: &App, user_id: &str, id: &str, content: &str) -> Result<()> {
    let content = clean_text(content, "Comment", 20_000)?;
    let mut tx = app.write().await?;
    let project_id: Option<String> = sqlx::query_scalar(
        "SELECT t.project_id FROM comments c JOIN tasks t ON t.id = c.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         WHERE c.id = $2 AND c.user_id = $1",
    )
    .bind(user_id)
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let project_id = project_id.ok_or_else(Error::not_found)?;
    sqlx::query("UPDATE comments SET content = $1 WHERE id = $2")
        .bind(content)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    let task_id: String = sqlx::query_scalar("SELECT task_id FROM comments WHERE id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    crate::sync::server::touch(&mut tx, &task_id).await?;
    tx.commit().await?;
    app.notify_project(&project_id).await
}

pub async fn edit_comment(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<CommentInput>,
) -> Result<StatusCode> {
    update_comment(&app, &user.id, &id, &input.content).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete one of your own comments.
pub async fn delete_comment(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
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
