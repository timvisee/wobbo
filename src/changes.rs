//! Notices every change to a task, whichever code makes it. Triggers in the
//! database record what is touched, and `Write::commit` turns that into activity
//! and events for webhooks within the same transaction.
//!
//! PostgreSQL and SQLite have different syntax for triggers, so these are not
//! part of the migrations. They include all columns, also those added later.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap},
    ops::{Deref, DerefMut},
};

use anyhow::Context;
use axum::{
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use serde_json::{Value, json};
use sqlx::Connection;

use crate::{
    App, activity,
    auth::ClientIp,
    db::{Conn, Db, now},
    error::Result,
    notify, sync,
    tasks::{self, Task},
    turns::Turns,
    waiting, webhooks,
};

/// Tables with the column that has the ID of the task, and what to notice.
const WATCHED: [(&str, &str, &[&str]); 5] = [
    ("tasks", "id", &["INSERT", "UPDATE", "DELETE"]),
    ("task_labels", "task_id", &["INSERT", "DELETE"]),
    ("comments", "task_id", &["INSERT", "DELETE"]),
    ("completions", "task_id", &["INSERT", "DELETE"]),
    ("guest_completions", "task_id", &["INSERT", "DELETE"]),
];

/// Create the triggers, or replace them in case the tables changed.
pub async fn install(db: &Db, postgres: bool) -> anyhow::Result<()> {
    let mut tx = db.begin().await?;
    if postgres {
        // Two servers may start at the same time.
        sqlx::raw_sql("LOCK TABLE task_changes IN ACCESS EXCLUSIVE MODE")
            .execute(&mut *tx)
            .await?;
        sqlx::raw_sql(
            "CREATE OR REPLACE FUNCTION record_task_change() RETURNS trigger LANGUAGE plpgsql AS $$
             DECLARE
                 changed JSONB := to_jsonb(CASE WHEN TG_OP = 'INSERT' THEN NEW ELSE OLD END);
             BEGIN
                 IF changed ->> TG_ARGV[0] IS NOT NULL
                     AND (TG_OP <> 'UPDATE' OR to_jsonb(OLD) - 'position' <> to_jsonb(NEW) - 'position')
                 THEN
                     INSERT INTO task_changes (seq, task_id, kind, data)
                     SELECT COALESCE(MAX(seq), 0) + 1, changed ->> TG_ARGV[0],
                         TG_TABLE_NAME || ' ' || TG_OP, changed::text
                     FROM task_changes;
                 END IF;
                 RETURN NULL;
             END $$",
        )
        .execute(&mut *tx)
        .await?;
    }
    for (table, id, operations) in WATCHED {
        for operation in operations {
            let name = format!("record_{table}_{}", operation.to_lowercase());
            let sql = if postgres {
                format!(
                    "CREATE OR REPLACE TRIGGER {name} AFTER {operation} ON {table}
                     FOR EACH ROW EXECUTE FUNCTION record_task_change('{id}')"
                )
            } else {
                let columns: Vec<String> =
                    sqlx::query_scalar("SELECT name FROM pragma_table_info($1)")
                        .bind(table)
                        .fetch_all(&mut *tx)
                        .await?;
                let row = if *operation == "INSERT" { "NEW" } else { "OLD" };
                let data: Vec<_> = columns
                    .iter()
                    .map(|name| format!("'{name}', {row}.\"{name}\""))
                    .collect();
                let mut when = format!("{row}.{id} IS NOT NULL");
                if *operation == "UPDATE" {
                    let differs: Vec<_> = columns
                        .iter()
                        .filter(|name| *name != "position")
                        .map(|name| format!("OLD.\"{name}\" IS NOT NEW.\"{name}\""))
                        .collect();
                    when += &format!(" AND ({})", differs.join(" OR "));
                }
                format!(
                    "DROP TRIGGER IF EXISTS {name};
                     CREATE TRIGGER {name} AFTER {operation} ON {table} WHEN {when} BEGIN
                         INSERT INTO task_changes (seq, task_id, kind, data)
                         VALUES ((SELECT COALESCE(MAX(seq), 0) + 1 FROM task_changes), {row}.{id},
                             '{table} {operation}', json_object({}));
                     END",
                    data.join(", ")
                )
            };
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
                .execute(&mut *tx)
                .await
                .with_context(|| format!("failed to create the trigger {name}"))?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Who makes the current request.
#[derive(Clone, Default)]
pub struct Actor {
    pub user_id: Option<String>,
    /// The name of someone without an account.
    pub guest: Option<String>,
    /// When it was done, in case that was offline.
    pub at: Option<i64>,
    /// The address that the request comes from.
    pub ip: String,
    /// The sync with another app that makes these changes, if one does.
    pub sync: Option<String>,
    /// Whether tasks that appear aren't new, such as from the trash or an import.
    pub brings_back: bool,
}

tokio::task_local! {
    static ACTOR: RefCell<Actor>;
}

/// Lets each request remember who makes it.
pub async fn with_actor(
    State(_): State<App>,
    ClientIp(ip): ClientIp,
    request: Request,
    next: Next,
) -> Response {
    // How long ago in milliseconds, as the clock of a device can be wrong.
    let ago = request.headers().get("x-wobbo-ago");
    let ago = ago.and_then(|ago| ago.to_str().ok()?.parse::<i64>().ok());
    let actor = Actor {
        at: ago.map(|ago| now().saturating_sub(ago)),
        ip,
        ..Default::default()
    };
    ACTOR.scope(RefCell::new(actor), next.run(request)).await
}

/// Remember who makes the current request in a task of its own as well.
pub fn keep_actor<F: Future>(work: F) -> impl Future<Output = F::Output> {
    let actor = ACTOR.try_with(|actor| actor.borrow().clone());
    ACTOR.scope(RefCell::new(actor.unwrap_or_default()), work)
}

/// Go on with something after answering the current request, as the same person.
pub fn spawn_as_actor(work: impl Future<Output = ()> + Send + 'static) {
    tokio::spawn(keep_actor(work));
}

/// Where the current request comes from, or nothing outside of requests.
pub fn client_ip() -> String {
    ACTOR
        .try_with(|actor| actor.borrow().ip.clone())
        .unwrap_or_default()
}

/// Changes from here on are made by this user.
pub fn set_actor(user_id: &str) {
    // There is none outside of requests.
    let _ = ACTOR.try_with(|actor| actor.borrow_mut().user_id = Some(user_id.to_owned()));
}

/// Changes from here on come from another app, through this sync.
pub fn set_sync(sync_id: &str) {
    let _ = ACTOR.try_with(|actor| actor.borrow_mut().sync = Some(sync_id.to_owned()));
}

/// Tasks that appear from here on were there before.
pub fn set_brings_back() {
    let _ = ACTOR.try_with(|actor| actor.borrow_mut().brings_back = true);
}

/// Changes from here on are made by someone without an account.
pub fn set_guest(name: &str) {
    let _ = ACTOR.try_with(|actor| actor.borrow_mut().guest = Some(name.to_owned()));
}

/// A transaction that changes something, see `App::write`.
pub struct Write {
    tx: sqlx::Transaction<'static, sqlx::Any>,
    app: App,
}

impl Deref for Write {
    type Target = Conn;

    fn deref(&self) -> &Conn {
        &self.tx
    }
}

impl DerefMut for Write {
    fn deref_mut(&mut self) -> &mut Conn {
        &mut self.tx
    }
}

impl Write {
    pub fn new(tx: sqlx::Transaction<'static, sqlx::Any>, app: App) -> Self {
        Self { tx, app }
    }

    pub async fn commit(mut self) -> Result<(), sqlx::Error> {
        let changed: Option<i64> = sqlx::query_scalar("SELECT seq FROM task_changes LIMIT 1")
            .fetch_optional(&mut *self.tx)
            .await?;
        if changed.is_none() {
            return self.tx.commit().await;
        }
        let actor = ACTOR.try_with(|actor| actor.borrow().clone());
        let actor = actor.unwrap_or_default();
        // A problem with any of this should not keep people from changing tasks.
        let mut nested = self.tx.begin().await?;
        let changes = match collect(&mut nested).await {
            Ok(changes) => {
                nested.commit().await?;
                changes
            }
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to read what changed: {error:?}");
                vec![]
            }
        };
        let mut nested = self.tx.begin().await?;
        let affected = match waiting::affected(&mut nested, &changes).await {
            Ok(users) => {
                nested.commit().await?;
                users
            }
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to find what waits for changes: {error:?}");
                BTreeSet::new()
            }
        };
        let mut nested = self.tx.begin().await?;
        match activity::record(&mut nested, &actor, &changes).await {
            Ok(()) => nested.commit().await?,
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to record activity: {error:?}");
            }
        }
        let mut nested = self.tx.begin().await?;
        match queue(&self.app, &mut nested, actor.user_id.clone(), &changes).await {
            Ok(()) => nested.commit().await?,
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to queue events for webhooks: {error:?}");
            }
        }
        let mut nested = self.tx.begin().await?;
        match notify::queue(&self.app, &mut nested, &actor, &changes).await {
            Ok(()) => nested.commit().await?,
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to queue notifications: {error:?}");
            }
        }
        let mut nested = self.tx.begin().await?;
        match sync::server::record(&mut nested, &changes).await {
            Ok(()) => nested.commit().await?,
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to record changes for other servers: {error:?}");
            }
        }
        let mut nested = self.tx.begin().await?;
        match sync::there::queue(&mut nested, actor.sync.as_deref()).await {
            Ok(()) => nested.commit().await?,
            Err(error) => {
                nested.rollback().await?;
                tracing::error!("failed to queue changes for another app: {error:?}");
            }
        }
        sqlx::query("DELETE FROM task_changes")
            .execute(&mut *self.tx)
            .await?;
        self.tx.commit().await?;
        if !affected.is_empty() {
            self.app.hub.notify(affected);
        }
        self.app.webhooks.wake();
        self.app.notifications.wake();
        self.app.wake_syncs();
        Ok(())
    }
}

/// Everything that happened to a task in one transaction.
#[derive(Default)]
struct Record {
    created: bool,
    /// The row as it was, if that changed.
    old: Option<Value>,
    /// Labels that were added or removed, in order.
    labels: Vec<(bool, String)>,
    comments: Vec<Value>,
    comments_deleted: i64,
    completed: Option<i64>,
    completion_undone: bool,
}

/// A task that changed. It was added when there is no task before, and deleted
/// when there is none after.
pub struct Change {
    pub id: String,
    pub before: Option<Task>,
    pub after: Option<Task>,
    /// Those that were added, as they are in the database.
    pub comments: Vec<Value>,
    /// When it was completed, also if it repeats and moved on to the next date.
    pub completed: Option<i64>,
    pub completion_undone: bool,
}

/// Everything that changed in this transaction, in order.
async fn collect(conn: &mut Conn) -> Result<Vec<Change>> {
    let rows: Vec<(String, String, String)> =
        sqlx::query_as("SELECT task_id, kind, data FROM task_changes ORDER BY seq")
            .fetch_all(&mut *conn)
            .await?;
    let mut order: Vec<String> = vec![];
    let mut records: HashMap<String, Record> = HashMap::new();
    for (task_id, kind, data) in rows {
        let data: Value = serde_json::from_str(&data)?;
        let record = records.entry(task_id.clone()).or_insert_with(|| {
            order.push(task_id);
            Record::default()
        });
        let name = || data["name"].as_str().unwrap_or_default().to_owned();
        match kind.as_str() {
            "tasks INSERT" if record.old.is_none() => record.created = true,
            "tasks UPDATE" | "tasks DELETE" if !record.created && record.old.is_none() => {
                record.old = Some(data);
            }
            "task_labels INSERT" => record.labels.push((true, name())),
            "task_labels DELETE" => record.labels.push((false, name())),
            "comments INSERT" => record.comments.push(data),
            "comments DELETE" => record.comments_deleted += 1,
            "completions INSERT" | "guest_completions INSERT" => {
                record.completed = data["completed_at"].as_i64();
            }
            "completions DELETE" | "guest_completions DELETE" => record.completion_undone = true,
            _ => {}
        }
    }

    let mut tasks = tasks::load_changed(conn).await?;
    let mut changes = Vec::with_capacity(order.len());
    for id in order {
        let record = records.remove(&id).unwrap_or_default();
        let after = tasks.remove(&id);
        let before = if record.created {
            None
        } else {
            before(&record, after.as_ref())?
        };
        changes.push(Change {
            id,
            before,
            after,
            comments: record.comments,
            completed: record.completed,
            completion_undone: record.completion_undone,
        });
    }
    Ok(changes)
}

async fn queue(
    app: &App,
    conn: &mut Conn,
    actor: Option<String>,
    changes: &[Change],
) -> Result<()> {
    let watched = webhooks::watched(conn).await?;
    if watched.is_empty() {
        return Ok(());
    }
    // Group by where the task is now, or was.
    let mut by_project: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for change in changes {
        for task in [&change.before, &change.after].into_iter().flatten() {
            if watched.contains_key(&task.project_id) {
                let ids = by_project.entry(&task.project_id).or_default();
                ids.insert(&change.id);
            }
        }
    }
    let mut queue = webhooks::Queue::new(app, watched, conn, actor).await?;
    let mut summarized: BTreeSet<&str> = BTreeSet::new();
    for (project_id, ids) in &by_project {
        if ids.len() > webhooks::MAX_EVENTS {
            queue.add_summary(conn, project_id, ids.len()).await?;
            summarized.insert(project_id);
        }
    }
    let each: BTreeSet<&str> = by_project.values().flatten().copied().collect();
    for change in changes {
        if each.contains(change.id.as_str()) {
            queue.add(conn, change, &summarized).await?;
        }
    }
    Ok(())
}

/// What a task was before it changed.
fn before(record: &Record, after: Option<&Task>) -> Result<Option<Task>> {
    let mut task: Task = match (&record.old, after) {
        (Some(old), _) => {
            let mut old = old.clone();
            old["labels"] = json!(
                after
                    .map(|task| &task.labels)
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
            );
            old["comment_count"] = json!(after.map_or(0, |task| task.comment_count));
            old["last_done_at"] = json!(after.and_then(|task| task.last_done_at));
            old["turns"] = json!(Turns::from(old["turns"].as_str().map(str::to_owned)));
            serde_json::from_value(old).context("a task has columns that can't be read back")?
        }
        (None, Some(after)) => after.clone(),
        (None, None) => return Ok(None),
    };
    for (added, name) in record.labels.iter().rev() {
        if *added {
            task.labels.remove(name);
        } else {
            task.labels.insert(name.clone());
        }
    }
    task.comment_count += record.comments_deleted - record.comments.len() as i64;
    Ok(Some(task))
}
