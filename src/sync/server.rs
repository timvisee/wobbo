//! Lets other Wobbo servers sync with this one, with an API key. The format is in
//! `format.rs` and described in `docs/sync-format.md`.
//!
//! This only answers. The server that syncs keeps track of what is the same as
//! here, and has the limits that keep it from changing too much.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use axum::{Json, extract::Query, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::Connection;

use super::format::{
    Account, Change, Comment, Done, Member, Page, Person, Project, Section, Send, Sent, Task,
    VERSION,
};
use crate::{
    App,
    auth::{clean_text, hash_token},
    bulk::Bulk,
    changes,
    db::{Conn, DAY_MS, Db, client_id, happened_ever, id_taken, new_id, now},
    error::{Error, Result},
    keys::{Access, Key},
    projects,
    tasks::{self, TaskInput},
};

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const MAX_CHANGES: usize = 500;
/// How long changes are remembered. Shorter than deleted tasks can be kept, and after
/// this everything is sent again.
pub const KEEP_MS: i64 = 90 * DAY_MS;
const OLDEST_MS: i64 = 80 * DAY_MS;

/// Give this server an ID if it has none.
pub async fn prepare(db: &Db) -> Result<()> {
    sqlx::query(
        "INSERT INTO sync_server (id) SELECT $1 WHERE NOT EXISTS (SELECT 1 FROM sync_server)",
    )
    .bind(new_id())
    .execute(db)
    .await?;
    Ok(())
}

pub async fn server_id(conn: &mut Conn) -> Result<String> {
    Ok(sqlx::query_scalar("SELECT id FROM sync_server LIMIT 1")
        .fetch_one(conn)
        .await?)
}

/// Remember that tasks changed. This is part of every transaction that does that.
pub async fn record(conn: &mut Conn, changes: &[changes::Change]) -> Result<()> {
    let seq = next(conn).await?;
    sqlx::query(
        "INSERT INTO sync_feed (task_id, seq)
         SELECT DISTINCT task_id, CAST($1 AS BIGINT) FROM task_changes WHERE 1 = 1
         ON CONFLICT (task_id) DO UPDATE SET seq = $1",
    )
    .bind(seq)
    .execute(&mut *conn)
    .await?;
    for change in changes {
        if let (Some(before), Some(after)) = (&change.before, &change.after)
            && before.project_id != after.project_id
        {
            sqlx::query("UPDATE sync_feed SET moved_from = $1 WHERE task_id = $2")
                .bind(&before.project_id)
                .bind(&change.id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// The same for something that isn't noticed by itself.
pub async fn touch(conn: &mut Conn, task_id: &str) -> Result<()> {
    let seq = next(conn).await?;
    sqlx::query(
        "INSERT INTO sync_feed (task_id, seq) VALUES ($1, $2)
         ON CONFLICT (task_id) DO UPDATE SET seq = $2",
    )
    .bind(task_id)
    .bind(seq)
    .execute(conn)
    .await?;
    Ok(())
}

async fn next(conn: &mut Conn) -> Result<i64> {
    Ok(latest(conn).await?.max(now() - 1) + 1)
}

async fn latest(conn: &mut Conn) -> Result<i64> {
    let seq = "SELECT COALESCE(MAX(seq), 0) FROM sync_feed";
    Ok(sqlx::query_scalar(seq).fetch_one(conn).await?)
}

/// What a project here is synced with.
#[derive(sqlx::FromRow)]
struct Followed {
    project_id: String,
    remote_id: String,
    follows: Option<String>,
    address: Option<String>,
    server: Option<String>,
}

const FOLLOWED: &str = "SELECT p.project_id, p.remote_id, p.follows, s.address, s.server
     FROM sync_projects p JOIN account_syncs s ON s.id = p.sync_id";

impl Followed {
    /// With all that it's synced with further on.
    fn all(self) -> Vec<String> {
        let text = self.follows.as_deref().unwrap_or("[]");
        let mut all: Vec<String> = serde_json::from_str(text).unwrap_or_default();
        all.extend(match self.address {
            Some(_) => self.server,
            None => Some(format!("other:{}", self.remote_id)),
        });
        all
    }
}

/// What a project is synced with, except directly with this server.
pub async fn follows(
    conn: &mut Conn,
    project_id: &str,
    except_server: Option<&str>,
) -> Result<BTreeSet<String>> {
    let sql = format!("{FOLLOWED} WHERE p.project_id = $1 AND p.included = 1");
    let rows: Vec<Followed> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(project_id)
        .fetch_all(conn)
        .await?;
    // Others in the project can sync it with the same one.
    let same = |row: &Followed| row.server.is_some() && row.server.as_deref() == except_server;
    let others = rows.into_iter().filter(|row| !same(row));
    Ok(others.flat_map(Followed::all).collect())
}

/// The same for all projects of someone.
async fn all_follows(conn: &mut Conn, user_id: &str) -> Result<HashMap<String, BTreeSet<String>>> {
    let sql = format!(
        "{FOLLOWED} JOIN project_members m ON m.project_id = p.project_id AND m.user_id = $1
         WHERE p.included = 1"
    );
    let rows: Vec<Followed> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_all(conn)
        .await?;
    let mut all: HashMap<_, BTreeSet<_>> = HashMap::new();
    for row in rows {
        let project = all.entry(row.project_id.clone()).or_default();
        project.extend(row.all());
    }
    Ok(all)
}

/// For anyone, to find out whether this is a server that can sync.
pub async fn hello(State(app): State<App>) -> Json<Value> {
    Json(json!({
        "app": "wobbo",
        "version": VERSION,
        "available": app.may_sync(),
        "exports": !app.options().maintenance,
        "name": app.options().name,
    }))
}

/// Why a server doesn't sync right now. The other one recognizes these, so don't
/// change them.
pub const IN_MAINTENANCE: &str = "This server is in maintenance";
pub const TURNED_OFF: &str = "Syncing is turned off on this server";

fn require_on(app: &App) -> Result<()> {
    if app.may_sync() {
        return Ok(());
    }
    let reason = match app.options().maintenance {
        true => IN_MAINTENANCE,
        false => TURNED_OFF,
    };
    Err(Error::Client(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        reason.into(),
    ))
}

#[derive(Deserialize)]
pub struct Since {
    #[serde(default)]
    cursor: String,
}

/// Where someone was the last time, with what they knew about projects.
struct Cursor {
    seq: i64,
    projects: String,
    rest: String,
}

impl Cursor {
    fn read(text: &str, latest: i64) -> Option<Self> {
        let mut parts = text.split('.');
        let seq = parts.next()?.parse().ok()?;
        let cursor = Self {
            seq,
            projects: parts.next()?.to_owned(),
            rest: parts.next()?.to_owned(),
        };
        // It's too long ago, or from a clock that was wrong.
        (seq > now() - OLDEST_MS && seq <= latest.max(now())).then_some(cursor)
    }
}

fn digest(value: &Value) -> String {
    hash_token(&value.to_string()).chars().take(16).collect()
}

fn of(task: &tasks::Task) -> Change {
    let set = Task {
        name: Some(task.content.clone()),
        description: Some(task.description.clone()),
        priority: Some(task.priority),
        date: Some(task.due_date.clone()),
        time: Some(task.due_time.clone()),
        repeat: Some(task.recurrence.clone()),
        labels: Some(task.labels.iter().cloned().collect()),
        project: Some(Some(task.project_id.clone())),
        section: Some(task.section_id.clone()),
        parent: Some(task.parent_id.clone()),
        assignee: Some(task.assignee_id.clone()),
        done: Some(task.completed_at.is_some()),
        done_at: task.completed_at,
        last_done_at: task.last_done_at,
        created_at: Some(task.created_at),
        position: Some(task.position),
    };
    Change::set("task", &task.id, set)
}

/// What changed since the cursor. Tasks that aren't there are never mentioned unless
/// someone deleted them.
pub async fn changes(
    State(app): State<App>,
    key: Key,
    Query(since): Query<Since>,
) -> Result<Json<Page>> {
    require_on(&app)?;
    key.require_read()?;
    let user_id = &key.user.id;
    let mut tx = app.db.begin().await?;
    // First, as what changes after this is told again the next time.
    let latest = latest(&mut tx).await?.max(now() - 60_000);
    // Things went back to how they were then, which is no change of its own.
    let restored: Option<i64> =
        sqlx::query_scalar("SELECT restored_at FROM server_options WHERE id = 1")
            .fetch_one(&mut *tx)
            .await?;
    let cursor = Cursor::read(&since.cursor, latest)
        .filter(|cursor| restored.is_none_or(|restored| cursor.seq > restored));

    let projects = projects::load_shared(&mut tx, user_id).await?;
    // Not those that are only there to change a template.
    let projects: Vec<_> = projects
        .into_iter()
        .filter(|p| key.allows(&p.id) && p.editing.is_none())
        .collect();
    let ids: BTreeSet<String> = projects.iter().map(|project| project.id.clone()).collect();
    let mut follows = all_follows(&mut tx, user_id).await?;
    let mut list = vec![];
    for project in projects {
        let set = Project {
            name: Some(project.name),
            color: Some(project.color),
            layout: Some(project.layout),
            position: Some(project.position),
            inbox: Some(project.is_inbox.0),
            archived: Some(project.archived.0),
            follows: Some(
                follows
                    .remove(&project.id)
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
            ),
        };
        list.push(Change::set("project", &project.id, set));
    }
    let sections: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT s.id, s.project_id, s.name, s.position FROM sections s
         JOIN project_members m ON m.project_id = s.project_id AND m.user_id = $1
         ORDER BY s.position, s.id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    for (id, project, name, position) in sections {
        if ids.contains(&project) {
            let set = Section {
                name: Some(name),
                project: Some(project),
                position: Some(position),
            };
            list.push(Change::set("section", &id, set));
        }
    }
    let members: Vec<(String, String, String, String)> = sqlx::query_as(
        "SELECT o.project_id, u.id, u.name, u.email FROM project_members o
         JOIN project_members m ON m.project_id = o.project_id AND m.user_id = $1
         JOIN users u ON u.id = o.user_id ORDER BY o.project_id, u.id",
    )
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut people = BTreeMap::new();
    for (project, id, name, email) in members {
        if ids.contains(&project) {
            let member = Member {
                project: Some(project.clone()),
                person: Some(id.clone()),
            };
            list.push(Change::set("member", &format!("{project} {id}"), member));
            people.insert(id, (name, email));
        }
    }
    for (id, (name, email)) in people {
        let set = Person {
            name: Some(name),
            email: Some(email),
        };
        list.push(Change::set("person", &id, set));
    }

    let now_known = Cursor {
        seq: latest,
        projects: digest(&json!(ids)),
        rest: digest(&json!(list)),
    };
    let mut changes = match &cursor {
        Some(cursor) if cursor.rest == now_known.rest => vec![],
        _ => list,
    };
    // Also those in projects that they didn't have access to before.
    let all = cursor
        .as_ref()
        .is_none_or(|cursor| cursor.projects != now_known.projects);
    let mut found = match all {
        true => tasks::load_open(&mut tx, user_id).await?,
        false => vec![],
    };
    if let Some(cursor) = &cursor {
        let known: HashSet<String> = found.iter().map(|task| task.id.clone()).collect();
        let changed = tasks::load_changed_since(&mut tx, user_id, cursor.seq).await?;
        found.extend(changed.into_iter().filter(|task| !known.contains(&task.id)));
    }
    found.retain(|task| ids.contains(&task.project_id));
    changes.extend(found.iter().map(of));
    if let Some(cursor) = &cursor {
        changes.extend(missing(&mut tx, user_id, cursor.seq, &ids, &found).await?);
    }
    let since = cursor.as_ref().filter(|_| !all).map(|cursor| cursor.seq);
    changes.extend(comments(&mut tx, user_id, since, &found).await?);

    let Cursor {
        seq,
        projects,
        rest,
    } = now_known;
    Ok(Json(Page {
        version: VERSION,
        cursor: format!("{seq}.{projects}.{rest}"),
        account: Account {
            id: user_id.clone(),
            name: key.user.email.clone(),
        },
        server: server_id(&mut tx).await?,
        can_write: key.access == Access::Write,
        changes,
    }))
}

/// Tasks that someone deleted or moved to where they can't be seen. Others that
/// aren't there anymore are only gone for a reason that nobody meant for them.
async fn missing(
    conn: &mut Conn,
    user_id: &str,
    since: i64,
    projects: &BTreeSet<String>,
    found: &[tasks::Task],
) -> Result<Vec<Change>> {
    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT f.task_id, f.moved_from, t.project_id FROM sync_feed f
         LEFT JOIN tasks t ON t.id = f.task_id WHERE f.seq > $1 ORDER BY f.seq, f.task_id",
    )
    .bind(since)
    .fetch_all(&mut *conn)
    .await?;
    let found: HashSet<&str> = found.iter().map(|task| task.id.as_str()).collect();
    let mut rows: Vec<_> = rows
        .into_iter()
        .filter(|(id, ..)| !found.contains(id.as_str()))
        .collect();
    // Most of them are about projects of others.
    rows.retain(|(_, from, now)| {
        now.is_none() || from.as_ref().is_some_and(|id| projects.contains(id))
    });
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let deleted: Vec<(String, String)> = sqlx::query_as(
        "SELECT d.project_id, d.data FROM deleted_tasks d
         JOIN project_members m ON m.project_id = d.project_id AND m.user_id = $1
         WHERE d.deleted_at > $2",
    )
    .bind(user_id)
    .bind(since - DAY_MS)
    .fetch_all(conn)
    .await?;
    let mut in_trash = HashSet::new();
    for (project_id, data) in deleted {
        if projects.contains(&project_id) {
            let data: Value = serde_json::from_str(&data).unwrap_or_default();
            let tasks = data["tasks"].as_array().into_iter().flatten();
            in_trash.extend(tasks.filter_map(|task| Some(task["id"].as_str()?.to_owned())));
        }
    }
    let changes = rows.into_iter().filter_map(|(id, _, place)| {
        if place.is_some() {
            let set = Task {
                project: Some(None),
                ..Task::default()
            };
            return Some(Change::set("task", &id, set));
        }
        in_trash.contains(&id).then(|| Change::deleted("task", &id))
    });
    Ok(changes.collect())
}

/// Comments on these tasks, those of tasks that changed since then.
async fn comments(
    conn: &mut Conn,
    user_id: &str,
    since: Option<i64>,
    found: &[tasks::Task],
) -> Result<Vec<Change>> {
    let has_comments = found.iter().filter(|task| task.comment_count > 0);
    let ids: HashSet<&str> = has_comments.map(|task| task.id.as_str()).collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let rows: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT c.id, c.task_id, c.content, c.created_at FROM comments c
         JOIN tasks t ON t.id = c.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         WHERE $2 = 0 OR c.task_id IN (SELECT task_id FROM sync_feed WHERE seq > $2)
         ORDER BY c.created_at, c.id",
    )
    .bind(user_id)
    .bind(since.unwrap_or(0))
    .fetch_all(conn)
    .await?;
    let rows = rows
        .into_iter()
        .filter(|(_, task, ..)| ids.contains(task.as_str()));
    Ok(rows
        .map(|(id, task, text, at)| {
            let set = Comment {
                task: Some(task),
                text: Some(text),
                at: Some(at),
            };
            Change::set("comment", &id, set)
        })
        .collect())
}

/// Do what another server asks. Each change works or fails by itself.
pub async fn apply(
    State(app): State<App>,
    key: Key,
    Bulk(input, _turn): Bulk<Send>,
) -> Result<Json<Sent>> {
    require_on(&app)?;
    key.require_write()?;
    if input.version != VERSION {
        return Err(Error::bad("This server doesn't know this version"));
    }
    if input.changes.len() > MAX_CHANGES {
        return Err(Error::bad(format!(
            "Send at most {MAX_CHANGES} changes at once"
        )));
    }
    let mut tx = app.write().await?;
    let mut work = Work {
        app: &app,
        key: &key,
        real: HashMap::new(),
        touched: BTreeSet::new(),
        new_projects: false,
    };
    let mut results = HashMap::new();
    for change in input.changes {
        let id = change.change.clone();
        if id.is_empty() || id.len() > 100 {
            return Err(Error::bad("Every change needs an ID of its own"));
        }
        let stored: Option<String> = sqlx::query_scalar(
            "SELECT result FROM sync_done WHERE user_id = $1 AND change_id = $2",
        )
        .bind(&key.user.id)
        .bind(&id)
        .fetch_optional(&mut *tx)
        .await?;
        let new = change.new.then(|| change.id.clone());
        let done = match stored {
            Some(stored) => serde_json::from_str(&stored)?,
            None => {
                let mut nested = tx.begin().await?;
                match work.change(&mut nested, change).await {
                    Ok(real) => {
                        let done = Done {
                            id: real,
                            ..Done::default()
                        };
                        sqlx::query(
                            "INSERT INTO sync_done (user_id, change_id, result, at)
                             VALUES ($1, $2, $3, $4)",
                        )
                        .bind(&key.user.id)
                        .bind(&id)
                        .bind(json!(done).to_string())
                        .bind(now())
                        .execute(&mut *nested)
                        .await?;
                        nested.commit().await?;
                        done
                    }
                    Err(Error::Client(status, message)) => {
                        nested.rollback().await?;
                        Done {
                            error: Some(message),
                            gone: status.as_u16() == 404,
                            ..Done::default()
                        }
                    }
                    Err(error) => return Err(error),
                }
            }
        };
        if let (Some(new), Some(real)) = (new, &done.id) {
            work.real.insert(new, real.clone());
        }
        results.insert(id, done);
    }
    let Work {
        touched,
        new_projects,
        ..
    } = work;
    tx.commit().await?;
    for id in touched {
        app.notify_project(&id).await?;
    }
    if new_projects {
        app.hub.notify([key.user.id]);
    }
    Ok(Json(Sent {
        version: VERSION,
        results,
    }))
}

struct Work<'a> {
    app: &'a App,
    key: &'a Key,
    /// The IDs of what was added, by those that it was sent with.
    real: HashMap<String, String>,
    touched: BTreeSet<String>,
    new_projects: bool,
}

impl Work<'_> {
    fn real(&self, id: &str) -> String {
        self.real.get(id).cloned().unwrap_or_else(|| id.to_owned())
    }

    /// Returns the ID if it's something new.
    async fn change(&mut self, conn: &mut Conn, change: Change) -> Result<Option<String>> {
        let set = Value::Object(change.set);
        let invalid = |_| Error::bad("This has a value that isn't possible");
        match (change.kind.as_str(), change.new, change.deleted) {
            ("project", true, false) => {
                let set = serde_json::from_value(set).map_err(invalid)?;
                self.project(conn, change.id, set).await.map(Some)
            }
            ("section", true, false) => {
                let set = serde_json::from_value(set).map_err(invalid)?;
                self.section(conn, change.id, set).await.map(Some)
            }
            ("comment", true, false) => {
                let set = serde_json::from_value(set).map_err(invalid)?;
                self.comment(conn, change.id, set).await.map(Some)
            }
            ("task", true, false) => {
                let set = serde_json::from_value(set).map_err(invalid)?;
                self.add(conn, change.id, set).await.map(Some)
            }
            ("task", false, false) => {
                let set = serde_json::from_value(set).map_err(invalid)?;
                let task = self.find(conn, &self.real(&change.id)).await?;
                self.update(conn, task, set).await.map(|()| None)
            }
            ("task", false, true) => {
                let task = self.find(conn, &self.real(&change.id)).await?;
                self.touched.insert(task.project_id.clone());
                tasks::move_to_trash(conn, &self.key.user.id, task).await?;
                Ok(None)
            }
            _ => Err(Error::bad("This server can't do that")),
        }
    }

    async fn find(&self, conn: &mut Conn, id: &str) -> Result<tasks::Task> {
        let task = tasks::find(conn, &self.key.user.id, id).await?;
        self.key.require_project(&task.project_id)?;
        Ok(task)
    }

    async fn require_project(&self, conn: &mut Conn, id: &str) -> Result<()> {
        self.key.require_project(id)?;
        projects::require_member(conn, &self.key.user.id, id).await?;
        Ok(())
    }

    async fn free(&self, conn: &mut Conn, table: &'static str, id: String) -> Result<String> {
        match client_id(Some(id)) {
            Ok(id) if !id_taken(conn, table, &id).await? => Ok(id),
            _ => Ok(new_id()),
        }
    }

    async fn project(&mut self, conn: &mut Conn, id: String, set: Project) -> Result<String> {
        if self.require_project(conn, &id).await.is_ok() {
            return Ok(id);
        }
        if self.key.projects.is_some() {
            return Err(Error::forbidden("the key is limited to certain projects"));
        }
        let user_id = &self.key.user.id;
        self.app.require_room_for_project(conn, user_id).await?;
        let name = clean_text(set.name.as_deref().unwrap_or_default(), "Name", 120)?;
        let color = set.color.as_deref();
        let color = color.and_then(|color| projects::clean_color(color).ok());
        let layout = set
            .layout
            .as_deref()
            .filter(|l| matches!(*l, "list" | "board"));
        let id = self.free(conn, "projects", id).await?;
        let (color, layout) = (color.unwrap_or("gray"), layout.unwrap_or("list"));
        projects::insert(conn, id.clone(), user_id, &name, color, layout, false).await?;
        self.new_projects = true;
        Ok(id)
    }

    async fn section(&mut self, conn: &mut Conn, id: String, set: Section) -> Result<String> {
        let project = self.real(&set.project.unwrap_or_default());
        self.require_project(conn, &project).await?;
        let name = clean_text(set.name.as_deref().unwrap_or_default(), "Name", 120)?;
        let same: Option<String> = sqlx::query_scalar(
            "SELECT id FROM sections WHERE project_id = $1 AND (id = $2 OR name = $3)
             ORDER BY CASE WHEN id = $2 THEN 0 ELSE 1 END, position LIMIT 1",
        )
        .bind(&project)
        .bind(&id)
        .bind(&name)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(id) = same {
            return Ok(id);
        }
        let id = self.free(conn, "sections", id).await?;
        self.touched.insert(project.clone());
        projects::insert_section(conn, id, &project, &name).await
    }

    async fn comment(&mut self, conn: &mut Conn, id: String, set: Comment) -> Result<String> {
        let task = self.real(&set.task.unwrap_or_default());
        let task = self.find(conn, &task).await?;
        let text = clean_text(set.text.as_deref().unwrap_or_default(), "Comment", 20_000)?;
        let same: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM comments WHERE id = $1 AND task_id = $2")
                .bind(&id)
                .bind(&task.id)
                .fetch_one(&mut *conn)
                .await?;
        if same > 0 {
            return Ok(id);
        }
        let id = self.free(conn, "comments", id).await?;
        sqlx::query(
            "INSERT INTO comments (id, task_id, user_id, content, created_at)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(&id)
        .bind(&task.id)
        .bind(&self.key.user.id)
        .bind(text)
        .bind(happened_ever(set.at))
        .execute(conn)
        .await?;
        self.touched.insert(task.project_id);
        Ok(id)
    }

    async fn add(&mut self, conn: &mut Conn, id: String, set: Task) -> Result<String> {
        // It has been here before, such as when it went around several servers.
        if self.find(conn, &id).await.is_ok() {
            return Ok(id);
        }
        let user_id = &self.key.user.id;
        let project = self.real(
            set.project
                .as_ref()
                .and_then(|p| p.as_deref())
                .unwrap_or(""),
        );
        self.require_project(conn, &project).await?;
        self.app.require_room(conn, &project, 1).await?;
        let id = self.free(conn, "tasks", id).await?;
        let mut task = tasks::Task::new(id.clone(), project, user_id);
        task.created_at = happened_ever(set.created_at);
        let input = self.input(conn, &task, &set).await?;
        if input.content.is_none() {
            return Err(Error::bad("it has no name"));
        }
        let project = task.project_id.clone();
        input.apply(conn, user_id, &mut task).await?;
        // With a parent, it goes where that is.
        if task.project_id != project {
            self.app.require_room(conn, &task.project_id, 1).await?;
        }
        tasks::append(conn, &mut task).await?;
        self.touched.insert(task.project_id);
        Ok(id)
    }

    async fn update(&mut self, conn: &mut Conn, mut task: tasks::Task, set: Task) -> Result<()> {
        let user_id = &self.key.user.id;
        self.touched.insert(task.project_id.clone());
        if set.done == Some(false) && task.completed_at.is_some() {
            tasks::unfinish(conn, &task).await?;
            task = self.find(conn, &task.id).await?;
        }
        // One that repeats, which has its next date already.
        if let Some(at) = set.last_done_at.filter(|_| task.completed_at.is_none())
            && task.last_done_at < Some(at)
        {
            tasks::insert_completion(conn, user_id, &task, happened_ever(Some(at))).await?;
        }
        let input = self.input(conn, &task, &set).await?;
        if let Some(project_id) = &input.project_id {
            self.require_project(conn, project_id).await?;
            if *project_id != task.project_id {
                self.app.require_room(conn, project_id, 1).await?;
            }
        }
        let before = json!(task);
        let project = input.project_id.clone();
        let project = project.unwrap_or_else(|| task.project_id.clone());
        input.apply(conn, user_id, &mut task).await?;
        if task.project_id != project {
            self.app.require_room(conn, &task.project_id, 1).await?;
        }
        if json!(task) != before {
            tasks::save(conn, &task).await?;
            // Nobody would find it in one that was completed meanwhile.
            if task.completed_at.is_none() && set.done != Some(true) {
                tasks::reopen_above(conn, &task.id).await?;
            }
        }
        self.touched.insert(task.project_id.clone());
        if set.done == Some(true) && task.completed_at.is_none() {
            let at = happened_ever(set.done_at);
            let today = chrono::Utc::now().date_naive();
            let task = task.for_good();
            tasks::finish(conn, &task, today, at).await?;
            tasks::insert_completion(conn, user_id, &task, at).await?;
        }
        Ok(())
    }

    async fn input(&self, conn: &mut Conn, task: &tasks::Task, set: &Task) -> Result<TaskInput> {
        let place = |id: &Option<Option<String>>| {
            let id = id.as_ref()?;
            Some(id.as_ref().map(|id| self.real(id)))
        };
        let project_id = place(&set.project).flatten();
        let mut assignee_id = set.assignee.clone();
        if let Some(Some(id)) = &assignee_id {
            let project_id = project_id.as_ref().unwrap_or(&task.project_id);
            if projects::require_member(conn, id, project_id)
                .await
                .is_err()
            {
                assignee_id = None;
            }
        }
        // The section of a subtask is that of its parent.
        let parent_id = place(&set.parent);
        if let Some(Some(id)) = &parent_id {
            // It moves to the project of that one, which the key may not be for.
            self.find(conn, id).await?;
        }
        let section_id = place(&set.section).filter(|_| !matches!(parent_id, Some(Some(_))));
        Ok(TaskInput {
            content: set.name.clone(),
            description: set.description.clone(),
            priority: set.priority,
            due_date: set.date.clone(),
            due_time: set.time.clone(),
            recurrence: set.repeat.clone(),
            labels: set.labels.clone(),
            project_id,
            section_id,
            parent_id,
            assignee_id,
            ..TaskInput::default()
        })
    }
}
