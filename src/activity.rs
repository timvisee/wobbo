//! What happened to tasks, and who did it. Entries are made of the changes that
//! `changes` notices, so nothing else has to think about it.
//!
//! An entry belongs to the project that the task was in at that time, and only
//! mentions what its members could see. A task that moves elsewhere gets one in
//! both projects.

use std::collections::{BTreeSet, HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    App,
    auth::User,
    changes::{Actor, Change},
    db::{Conn, Db, happened, new_id, now},
    error::{Error, Result},
    projects::require_member,
    tasks::Task,
};

const MINUTE_MS: i64 = 60 * 1000;
/// Edits that follow each other within this time become one entry.
const MERGE_MS: i64 = 5 * MINUTE_MS;
/// Undoing something within this time removes its entry.
const UNDO_MS: i64 = 10 * MINUTE_MS;
/// Summarize when more tasks than this change at once, such as with an import.
const MAX_ENTRIES: usize = 20;

struct Entry<'a> {
    project_id: &'a str,
    task_id: Option<&'a str>,
    user_id: Option<String>,
    guest: Option<String>,
    at: i64,
    kind: &'static str,
    content: &'a str,
    changes: Map<String, Value>,
    quiet: bool,
}

impl<'a> Entry<'a> {
    fn new(actor: &Actor, task: &'a Task, kind: &'static str) -> Self {
        Self {
            project_id: &task.project_id,
            task_id: Some(&task.id),
            user_id: actor.user_id.clone(),
            guest: actor.guest.clone(),
            at: happened(actor.at),
            kind,
            content: &task.content,
            changes: Map::new(),
            quiet: false,
        }
    }
}

/// Whether someone completed it, by itself or along with what it is part of.
pub fn completed(change: &Change) -> bool {
    let is_done = |task: &Option<Task>| task.as_ref().is_some_and(|t| t.completed_at.is_some());
    change.after.is_some()
        && (change.completed.is_some() || (is_done(&change.after) && !is_done(&change.before)))
}

fn moved(change: &Change) -> bool {
    matches!((&change.before, &change.after), (Some(a), Some(b)) if a.project_id != b.project_id)
}

/// Add entries for everything that changed in a transaction.
pub async fn record(conn: &mut Conn, actor: &Actor, changes: &[Change]) -> Result<()> {
    // Someone who deletes their account isn't there anymore by now.
    let known: Option<String> = sqlx::query_scalar("SELECT id FROM users WHERE id = $1")
        .bind(&actor.user_id)
        .fetch_optional(&mut *conn)
        .await?;
    let actor = &Actor {
        user_id: known,
        ..actor.clone()
    };
    let ids = |is: fn(&Change) -> bool| -> HashSet<&str> {
        let changes = changes.iter().filter(|change| is(change));
        changes.map(|change| change.id.as_str()).collect()
    };
    let all_completed = ids(completed);
    let all_moved = ids(moved);
    let all_added = ids(|change| change.before.is_none());
    let all_deleted = ids(|change| change.after.is_none());
    let mut lookup = Lookup::default();

    let mut entries = vec![];
    for change in changes {
        let Some(task) = change.after.as_ref().or(change.before.as_ref()) else {
            continue; // Added and deleted at once.
        };
        let parent = task.parent_id.as_deref().unwrap_or_default();
        let entry = |task, kind| Entry::new(actor, task, kind);
        match (&change.before, &change.after) {
            (None, Some(after)) => {
                let mut added = entry(after, "added");
                added.at = after.created_at.min(now());
                if after.created_by.is_some() {
                    added.user_id = after.created_by.clone();
                    added.guest = None;
                }
                entries.push(added);
                if let Some(at) = after.completed_at {
                    let mut done = entry(after, "completed");
                    done.at = at.min(now());
                    done.quiet = all_completed.contains(parent);
                    entries.push(done);
                }
            }
            (Some(before), None) => {
                let mut deleted = entry(before, "deleted");
                deleted.quiet = all_deleted.contains(parent);
                entries.push(deleted);
            }
            (Some(before), Some(after)) if moved(change) => {
                let quiet = all_moved.contains(parent);
                let to = |id: &str| Map::from_iter([("project_id".to_owned(), json!(id))]);
                let mut away = entry(before, "moved_away");
                (away.changes, away.quiet) = (to(&after.project_id), quiet);
                let mut here = entry(after, "moved_here");
                (here.changes, here.quiet) = (to(&before.project_id), quiet);
                entries.extend([away, here]);
            }
            (Some(before), Some(after)) => {
                let mut fields = differences(conn, &mut lookup, before, after).await?;
                if completed(change) {
                    let mut done = entry(after, "completed");
                    done.at = change.completed.or(after.completed_at).unwrap_or(done.at);
                    done.quiet = all_completed.contains(parent);
                    // What it repeats with, and whose turn it is then.
                    fields.retain(|name, _| ["due", "assignee_id"].contains(&name.as_str()));
                    done.changes = fields;
                    entries.push(done);
                } else if before.completed_at.is_some() && after.completed_at.is_none() {
                    // Subtasks start over along with a repeating task.
                    if !all_completed.contains(parent) {
                        let mut reopened = entry(after, "reopened");
                        reopened.quiet = changes.iter().any(|other| {
                            let was_done = other.before.as_ref().map(|b| b.completed_at.is_some());
                            other.id == parent && was_done == Some(true)
                        });
                        entries.push(reopened);
                    }
                } else if change.completion_undone && fields.contains_key("due") {
                    entries.push(entry(after, "reopened"));
                } else {
                    // Tasks no longer wait for one that is gone or done.
                    let released = fields.get("waits_for").is_some_and(|w| w["to"].is_null());
                    if released && !(all_completed.is_empty() && all_deleted.is_empty()) {
                        fields.remove("waits_for");
                    }
                    // Subtasks follow what they are part of.
                    if changes.iter().any(|other| other.id == parent) {
                        fields.remove("section");
                    }
                    if !fields.is_empty() {
                        let mut changed = entry(after, "changed");
                        changed.changes = fields;
                        entries.push(changed);
                    }
                }
                for comment in &change.comments {
                    let mut commented = entry(after, "commented");
                    commented.at = comment["created_at"].as_i64().unwrap_or(commented.at);
                    entries.push(commented);
                }
            }
            (None, None) => {}
        }
    }

    // Deleting a project deletes its tasks too.
    let mut projects = HashSet::new();
    for id in entries
        .iter()
        .map(|e| e.project_id)
        .collect::<BTreeSet<_>>()
    {
        let found: Option<String> = sqlx::query_scalar("SELECT id FROM projects WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
        projects.extend(found.map(|_| id));
    }
    entries.retain(|entry| projects.contains(entry.project_id));

    let mut count: HashMap<&str, HashSet<&str>> = HashMap::new();
    for entry in entries.iter().filter(|entry| !entry.quiet) {
        let ids = count.entry(entry.project_id).or_default();
        ids.extend(entry.task_id);
    }
    count.retain(|_, ids| ids.len() > MAX_ENTRIES);
    for (project_id, ids) in &count {
        let what = if ids.is_subset(&all_added) {
            "added"
        } else if ids.is_subset(&all_deleted) {
            "deleted"
        } else if ids.is_subset(&all_completed) {
            "completed"
        } else {
            "changed"
        };
        let summary = Entry {
            project_id,
            task_id: None,
            user_id: actor.user_id.clone(),
            guest: actor.guest.clone(),
            at: happened(actor.at),
            kind: "summary",
            content: "",
            changes: Map::from_iter([
                ("count".to_owned(), json!(ids.len())),
                ("what".to_owned(), json!(what)),
            ]),
            quiet: false,
        };
        insert(conn, vec![summary]).await?;
    }
    // Saves looking for the history of each new task.
    let any_history: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM activity WHERE task_id IN (SELECT task_id FROM task_changes)",
    )
    .fetch_one(&mut *conn)
    .await?;
    let mut added = vec![];
    for mut entry in entries {
        let many = count.contains_key(entry.project_id);
        entry.quiet |= many;
        let was_added = entry.task_id.is_some_and(|id| all_added.contains(id));
        let alone = any_history == 0 || (many && entry.kind == "changed");
        if alone || !settle(conn, actor, &mut entry, was_added).await? {
            added.push(entry);
        }
    }
    insert(conn, added).await
}

#[derive(sqlx::FromRow)]
struct Last {
    id: String,
    project_id: String,
    kind: String,
    user_id: Option<String>,
    guest: Option<String>,
    at: i64,
    changes: String,
    quiet: i64,
}

/// See whether an entry follows from what happened right before. Returns true
/// when that took care of it.
async fn settle(
    conn: &mut Conn,
    actor: &Actor,
    entry: &mut Entry<'_>,
    was_added: bool,
) -> Result<bool> {
    // What it could take back or continue.
    let kind = match entry.kind {
        "reopened" => "completed",
        "completed" if was_added => "completed",
        "added" | "changed" => "",
        _ => return Ok(false),
    };
    let last: Option<Last> = sqlx::query_as(
        "SELECT id, project_id, kind, user_id, guest, at, changes, quiet FROM activity
         WHERE task_id = $1 AND (kind = $2 OR $2 = '') ORDER BY at DESC, id DESC LIMIT 1",
    )
    .bind(entry.task_id)
    .bind(kind)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(last) = last else {
        return Ok(false);
    };
    if entry.kind == "added" {
        // There is only something about it already when it was in the trash.
        entry.kind = "restored";
        entry.user_id = actor.user_id.clone();
        entry.guest = actor.guest.clone();
        entry.at = happened(actor.at);
    }
    let same_person = last.user_id == entry.user_id && last.guest == entry.guest;
    let passed = entry.at - last.at;
    match entry.kind {
        "completed" => Ok(last.at == entry.at),
        "restored" | "reopened" => {
            let undone = same_person
                && passed <= UNDO_MS
                && ["deleted", "completed"].contains(&last.kind.as_str());
            if undone {
                delete_entry(conn, &last.id).await?;
            }
            Ok(undone)
        }
        _ => {
            let continues = same_person
                && last.kind == "changed"
                && last.project_id == entry.project_id
                && (last.quiet == 1) == entry.quiet
                && (0..=MERGE_MS).contains(&passed);
            if !continues {
                return Ok(false);
            }
            let mut changes: Map<String, Value> =
                serde_json::from_str(&last.changes).unwrap_or_default();
            for (name, change) in std::mem::take(&mut entry.changes) {
                match changes.get_mut(&name) {
                    Some(earlier) if earlier.is_object() => earlier["to"] = change["to"].clone(),
                    _ => {
                        changes.insert(name, change);
                    }
                }
            }
            changes.retain(|_, change| !change.is_object() || change["from"] != change["to"]);
            if changes.is_empty() {
                delete_entry(conn, &last.id).await?;
                return Ok(true);
            }
            sqlx::query("UPDATE activity SET changes = $1, at = $2, content = $3 WHERE id = $4")
                .bind(json!(changes).to_string())
                .bind(entry.at)
                .bind(entry.content)
                .bind(&last.id)
                .execute(conn)
                .await?;
            Ok(true)
        }
    }
}

async fn delete_entry(conn: &mut Conn, id: &str) -> Result<()> {
    sqlx::query("DELETE FROM activity WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn insert(conn: &mut Conn, entries: Vec<Entry<'_>>) -> Result<()> {
    let mut entries = entries.into_iter().peekable();
    while entries.peek().is_some() {
        let part: Vec<_> = entries.by_ref().take(200).collect();
        let row = |i: usize| {
            let values: Vec<_> = (i * 10 + 1..=i * 10 + 10)
                .map(|n| format!("${n}"))
                .collect();
            format!("({})", values.join(", "))
        };
        let rows: Vec<_> = (0..part.len()).map(row).collect();
        let sql = format!(
            "INSERT INTO activity (id, project_id, task_id, user_id, guest, at, kind, content, changes, quiet)
             VALUES {}",
            rows.join(", ")
        );
        let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
        for entry in part {
            query = query
                .bind(new_id())
                .bind(entry.project_id)
                .bind(entry.task_id)
                .bind(entry.user_id)
                .bind(entry.guest)
                .bind(entry.at)
                .bind(entry.kind)
                .bind(entry.content)
                .bind(json!(entry.changes).to_string())
                .bind(entry.quiet as i64);
        }
        query.execute(&mut *conn).await?;
    }
    Ok(())
}

/// What sections and tasks are called, which is remembered as they can be gone
/// later. Many tasks can refer to the same one.
#[derive(Default)]
struct Lookup(HashMap<String, String>);

impl Lookup {
    async fn name(
        &mut self,
        conn: &mut Conn,
        sql: &'static str,
        id: &Option<String>,
    ) -> Result<Value> {
        let Some(id) = id else {
            return Ok(Value::Null);
        };
        if !self.0.contains_key(id) {
            let name: Option<String> = sqlx::query_scalar(sql)
                .bind(id)
                .fetch_optional(conn)
                .await?;
            self.0.insert(id.clone(), name.unwrap_or_default());
        }
        Ok(json!(self.0[id]))
    }
}

/// What a task that another one waits for is called. Empty when it's in another
/// project, as not everyone may know about it.
async fn other_name(conn: &mut Conn, id: &Option<String>, project_id: &str) -> Result<Value> {
    let Some(id) = id else {
        return Ok(Value::Null);
    };
    let name: Option<String> =
        sqlx::query_scalar("SELECT content FROM tasks WHERE id = $1 AND project_id = $2")
            .bind(id)
            .bind(project_id)
            .fetch_optional(conn)
            .await?;
    Ok(json!(name.unwrap_or_default()))
}

/// What changed about a task that stayed in its project.
async fn differences(
    conn: &mut Conn,
    lookup: &mut Lookup,
    before: &Task,
    after: &Task,
) -> Result<Map<String, Value>> {
    const SECTION: &str = "SELECT name FROM sections WHERE id = $1";
    const TASK: &str = "SELECT content FROM tasks WHERE id = $1";
    let mut changes = Map::new();
    let mut add = |name: &str, from: Value, to: Value| {
        if from != to {
            changes.insert(name.to_owned(), json!({ "from": from, "to": to }));
        }
    };
    let due = |task: &Task| json!({ "due_date": task.due_date, "due_time": task.due_time, "recurrence": task.recurrence });
    add("content", json!(before.content), json!(after.content));
    add("due", due(before), due(after));
    add("priority", json!(before.priority), json!(after.priority));
    add(
        "assignee_id",
        json!(before.assignee_id),
        json!(after.assignee_id),
    );
    add("labels", json!(before.labels), json!(after.labels));
    add(
        "wait_until",
        json!(before.wait_until),
        json!(after.wait_until),
    );
    for (name, sql, from, to) in [
        ("section", SECTION, &before.section_id, &after.section_id),
        ("parent", TASK, &before.parent_id, &after.parent_id),
    ] {
        if from != to {
            let from = lookup.name(conn, sql, from).await?;
            let to = lookup.name(conn, sql, to).await?;
            changes.insert(name.to_owned(), json!({ "from": from, "to": to }));
        }
    }
    if before.waits_for != after.waits_for {
        let from = other_name(conn, &before.waits_for, &after.project_id).await?;
        let to = other_name(conn, &after.waits_for, &after.project_id).await?;
        changes.insert("waits_for".to_owned(), json!({ "from": from, "to": to }));
    }
    // These are too much to repeat here.
    if before.description != after.description {
        changes.insert("description".to_owned(), json!(true));
    }
    if before.turns != after.turns {
        changes.insert("turns".to_owned(), json!(true));
    }
    Ok(changes)
}

/// Remove everything about a task that is gone for good.
pub async fn forget(conn: &mut Conn, task_id: &str) -> Result<()> {
    sqlx::query(
        "DELETE FROM activity WHERE task_id = $1
         AND NOT EXISTS (SELECT 1 FROM tasks WHERE id = $1)",
    )
    .bind(task_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Forget what is old. Returns how much that was.
pub async fn clean_up(db: &Db, deleted_before: i64, before: i64) -> anyhow::Result<u64> {
    // Nobody can bring these tasks back anymore.
    let gone = sqlx::query(
        "DELETE FROM activity WHERE task_id IS NOT NULL
         AND NOT EXISTS (SELECT 1 FROM tasks t WHERE t.id = activity.task_id)
         AND NOT EXISTS (SELECT 1 FROM activity d
            WHERE d.task_id = activity.task_id AND d.kind = 'deleted' AND d.at >= $1)",
    )
    .bind(deleted_before)
    .execute(db)
    .await?;
    let old = sqlx::query("DELETE FROM activity WHERE at < $1 AND kind <> 'added'")
        .bind(before)
        .execute(db)
        .await?;
    Ok(gone.rows_affected() + old.rows_affected())
}

// Showing it.

#[derive(Serialize)]
pub struct Person {
    /// None for people without an account.
    pub id: Option<String>,
    pub name: String,
}

#[derive(Serialize)]
pub struct Shown {
    pub id: String,
    pub project_id: String,
    pub task_id: Option<String>,
    pub user: Option<Person>,
    pub at: i64,
    pub kind: String,
    pub content: String,
    pub changes: Map<String, Value>,
    /// Where the task is now: `open`, `completed`, `trash` or `gone`, which can
    /// also mean that the user has no access anymore.
    pub task: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    project_id: String,
    task_id: Option<String>,
    user_id: Option<String>,
    user_name: Option<String>,
    guest: Option<String>,
    at: i64,
    kind: String,
    content: String,
    changes: String,
    task: String,
}

#[derive(Default)]
pub struct Filter {
    /// Otherwise all that the user has access to.
    pub projects: Option<BTreeSet<String>>,
    pub project_id: Option<String>,
    pub task_id: Option<String>,
    pub user_id: Option<String>,
    pub cursor: Option<String>,
    pub limit: usize,
}

#[derive(Serialize)]
pub struct Page {
    pub items: Vec<Shown>,
    pub next_cursor: Option<String>,
}

/// The latest first. Only includes projects that the user is a member of now.
pub async fn load(conn: &mut Conn, user_id: &str, filter: Filter) -> Result<Page> {
    let mine: Vec<String> =
        sqlx::query_scalar("SELECT project_id FROM project_members WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await?;
    let mut visible: BTreeSet<_> = mine.into_iter().collect();
    if let Some(projects) = &filter.projects {
        visible.retain(|id| projects.contains(id));
    }

    let mut args = vec![];
    let mut arg = |value: String| {
        args.push(value);
        format!("${}", args.len() + 1)
    };
    let mut conditions = vec![];
    if filter.projects.is_some() {
        let ids: Vec<_> = visible.iter().cloned().map(&mut arg).collect();
        conditions.push(match ids.is_empty() {
            true => "1 = 0".to_owned(),
            false => format!("a.project_id IN ({})", ids.join(", ")),
        });
    }
    match &filter.task_id {
        Some(id) => conditions.push(format!("a.task_id = {}", arg(id.clone()))),
        // With an equals sign, SQLite would use the index on this, which is for everyone.
        None => conditions.push("a.quiet < 1".to_owned()),
    }
    if let Some(id) = &filter.project_id {
        conditions.push(format!("a.project_id = {}", arg(id.clone())));
    }
    if let Some(id) = &filter.user_id {
        conditions.push(format!("a.user_id = {}", arg(id.clone())));
    }
    if let Some(cursor) = &filter.cursor {
        let parts = cursor.split_once('.');
        let at = parts.and_then(|(at, id)| Some((at.parse::<i64>().ok()?, id)));
        let (at, id) = at.ok_or_else(|| Error::bad("Invalid cursor"))?;
        let id = arg(id.to_owned());
        conditions.push(format!("(a.at < {at} OR (a.at = {at} AND a.id < {id}))"));
    }
    let conditions = conditions.join(" AND ");
    let limit = filter.limit + 1;
    // Look at only the latest ones of each project. Otherwise the database goes
    // through everything that ever happened, of this user or even of everyone.
    let (recent, from) = match filter.task_id {
        Some(_) => (
            String::new(),
            "activity a JOIN project_members m ON m.project_id = a.project_id AND m.user_id = $1",
        ),
        None => (
            format!(
                "WITH recent (project_id, since) AS MATERIALIZED (
                    SELECT m.project_id, COALESCE((
                        SELECT a.at FROM activity a WHERE a.project_id = m.project_id AND {conditions}
                        ORDER BY a.at DESC LIMIT 1 OFFSET {}
                    ), 0) FROM project_members m WHERE m.user_id = $1
                 )",
                filter.limit
            ),
            "recent CROSS JOIN activity a",
        ),
    };
    let since = match filter.task_id {
        Some(_) => "",
        None => "a.project_id = recent.project_id AND a.at >= recent.since AND",
    };
    let sql = format!(
        "{recent} SELECT a.id, a.project_id, a.task_id, a.user_id, u.name AS user_name, a.guest, a.at, a.kind,
            a.content, a.changes, CASE WHEN t.completed_at IS NOT NULL THEN 'completed'
                WHEN t.id IS NOT NULL THEN 'open' WHEN d.id IS NOT NULL THEN 'trash' ELSE 'gone' END AS task
         FROM {from}
         LEFT JOIN users u ON u.id = a.user_id
         LEFT JOIN tasks t ON t.id = a.task_id
            AND t.project_id IN (SELECT project_id FROM project_members WHERE user_id = $1)
         LEFT JOIN deleted_tasks d ON d.id = a.task_id AND d.project_id = a.project_id
         WHERE {since} {conditions} ORDER BY a.at DESC, a.id DESC LIMIT {limit}",
    );
    let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(user_id);
    for value in args {
        query = query.bind(value);
    }
    let mut rows: Vec<Row> = query.fetch_all(&mut *conn).await?;
    let more = rows.len() > filter.limit;
    rows.truncate(filter.limit);
    let next_cursor = rows.last().filter(|_| more);
    let next_cursor = next_cursor.map(|row| format!("{}.{}", row.at, row.id));

    let mut names: HashMap<String, Option<String>> = HashMap::new();
    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        let mut changes: Map<String, Value> =
            serde_json::from_str(&row.changes).unwrap_or_default();
        if let Some(project) = changes.get_mut("project_id") {
            let known = project.as_str().is_some_and(|id| visible.contains(id));
            // The other project has an entry about this too.
            if known && row.kind == "moved_away" && filter.project_id.is_none() {
                continue;
            }
            if !known {
                *project = Value::Null;
            }
        }
        if let Some(assignees) = changes.remove("assignee_id") {
            let mut named = Map::new();
            for side in ["from", "to"] {
                let person = match assignees[side].as_str() {
                    None => Value::Null,
                    Some(id) => {
                        if !names.contains_key(id) {
                            let name = sqlx::query_scalar("SELECT name FROM users WHERE id = $1")
                                .bind(id)
                                .fetch_optional(&mut *conn)
                                .await?;
                            names.insert(id.to_owned(), name);
                        }
                        json!({ "id": id, "name": names[id].as_deref().unwrap_or("Former user") })
                    }
                };
                named.insert(side.to_owned(), person);
            }
            changes.insert("assignee".to_owned(), named.into());
        }
        let user = match (row.user_id, row.user_name, row.guest) {
            (Some(id), Some(name), _) => Some(Person { id: Some(id), name }),
            (_, _, Some(name)) if name.is_empty() => Some(Person {
                id: None,
                name: "A guest".to_owned(),
            }),
            (_, _, Some(name)) => Some(Person {
                id: None,
                name: format!("{name} (guest)"),
            }),
            _ => None,
        };
        items.push(Shown {
            id: row.id,
            project_id: row.project_id,
            task_id: row.task_id,
            user,
            at: row.at,
            kind: row.kind,
            content: row.content,
            changes,
            task: row.task,
        });
    }
    Ok(Page { items, next_cursor })
}

#[derive(Deserialize)]
pub struct Search {
    project_id: Option<String>,
    user_id: Option<String>,
    cursor: Option<String>,
    limit: Option<usize>,
}

pub async fn list(
    State(app): State<App>,
    user: User,
    Query(search): Query<Search>,
) -> Result<Json<Page>> {
    let mut tx = app.db.begin().await?;
    if let Some(id) = &search.project_id {
        require_member(&mut tx, &user.id, id).await?;
    }
    let filter = Filter {
        project_id: search.project_id,
        user_id: search.user_id,
        cursor: search.cursor,
        limit: search.limit.unwrap_or(50).clamp(1, 200),
        ..Default::default()
    };
    Ok(Json(load(&mut tx, &user.id, filter).await?))
}

/// Everything about one task, also when it was deleted.
pub async fn of_task(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Query(search): Query<Search>,
) -> Result<Json<Page>> {
    let mut tx = app.db.begin().await?;
    let filter = Filter {
        task_id: Some(id),
        cursor: search.cursor,
        limit: search.limit.unwrap_or(50).clamp(1, 200),
        ..Default::default()
    };
    Ok(Json(load(&mut tx, &user.id, filter).await?))
}
