//! Webhooks tell other services when something changes. Users manage them here,
//! `changes.rs` notices what changes, and `delivery.rs` sends it.
//!
//! What is sent is part of the public API, see `api.rs`. It may only change in
//! compatible ways, and is described by `docs/openapi.json`.

use std::collections::{BTreeSet, HashMap};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::{
    App,
    api::{CommentOut, TaskOut, timestamp},
    audit::{self, Area},
    auth::{User, clean_text},
    changes::Change,
    config::Webhooks,
    db::{Conn, DAY_MS, Flag, new_id, now},
    delivery::{self, Outcome},
    demo_accounts,
    error::{Error, Result},
    options::has_room,
    projects::require_member,
    tasks::{Task, nullable},
};

const EVENTS: [&str; 7] = [
    "task.added",
    "task.changed",
    "task.completed",
    "task.reopened",
    "task.deleted",
    "task.assigned",
    "comment.added",
];
/// Sent instead when more tasks than this change at once, such as an import.
const SUMMARY: &str = "project.changed";
pub const MAX_EVENTS: usize = 100;

/// Events that can wait for a service that doesn't respond.
const MAX_WAITING: i64 = 1000;
/// How long deliveries are kept, whether they arrived or not.
pub const KEEP_DELIVERIES_MS: i64 = 7 * DAY_MS;

// Queueing events.

pub struct Watcher {
    id: String,
    events: String,
}

/// The webhooks that are interested in each project. Their owner has access to
/// the project, and an account that isn't disabled.
pub async fn watched(conn: &mut Conn) -> Result<HashMap<String, Vec<Watcher>>> {
    let rows: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT m.project_id, w.id, w.events FROM webhooks w
         JOIN users u ON u.id = w.user_id AND u.disabled = 0
         JOIN project_members m ON m.user_id = w.user_id
         WHERE w.enabled = 1 AND (w.all_projects = 1 OR m.project_id IN
            (SELECT p.project_id FROM webhook_projects p WHERE p.webhook_id = w.id))
         ORDER BY w.id",
    )
    .fetch_all(conn)
    .await?;
    let mut watched: HashMap<String, Vec<Watcher>> = HashMap::new();
    for (project_id, id, events) in rows {
        let watcher = Watcher { id, events };
        watched.entry(project_id).or_default().push(watcher);
    }
    Ok(watched)
}

/// Puts events in the queue of every webhook that wants them.
pub struct Queue<'a> {
    app: &'a App,
    watched: HashMap<String, Vec<Watcher>>,
    /// Who made the changes.
    user: Value,
    /// Number of events that wait, by webhook.
    waiting: HashMap<String, i64>,
}

impl<'a> Queue<'a> {
    pub async fn new(
        app: &'a App,
        watched: HashMap<String, Vec<Watcher>>,
        conn: &mut Conn,
        user_id: Option<String>,
    ) -> Result<Self> {
        let name = match &user_id {
            Some(id) => user_name(conn, id).await?,
            None => None,
        };
        Ok(Self {
            app,
            watched,
            user: name.map_or(Value::Null, |name| json!({ "id": user_id, "name": name })),
            waiting: HashMap::new(),
        })
    }

    /// Not for those who get a summary of one of its projects already.
    pub async fn add(
        &mut self,
        conn: &mut Conn,
        change: &Change,
        summarized: &BTreeSet<&str>,
    ) -> Result<()> {
        let sees = |task: &Option<Task>, id: &str| {
            let project = task.as_ref().map(|task| &task.project_id);
            let watchers = project.and_then(|id| self.watched.get(id));
            watchers.is_some_and(|watchers| watchers.iter().any(|w| w.id == id))
        };
        // Those that see where the task is or was. If they only see one of
        // these, it was added or deleted as far as they can tell.
        let tasks = [&change.before, &change.after];
        let projects: BTreeSet<_> = tasks.into_iter().flatten().map(|t| &t.project_id).collect();
        let mut watchers: Vec<(String, String, bool, bool)> = vec![];
        for watcher in projects
            .iter()
            .filter_map(|id| self.watched.get(*id))
            .flatten()
        {
            let knows = projects.iter().any(|id| {
                let watches = |all: &Vec<Watcher>| all.iter().any(|w| w.id == watcher.id);
                summarized.contains(id.as_str()) && self.watched.get(*id).is_some_and(watches)
            });
            if !knows && watchers.iter().all(|(id, ..)| *id != watcher.id) {
                let before = sees(&change.before, &watcher.id);
                let after = sees(&change.after, &watcher.id);
                watchers.push((watcher.id.clone(), watcher.events.clone(), before, after));
            }
        }
        for (id, wanted, before, after) in watchers {
            let before = change.before.as_ref().filter(|_| before);
            let after = change.after.as_ref().filter(|_| after);
            let Some(task) = after.or(before) else {
                continue;
            };
            for (event, details) in self.events(conn, change, before, after).await? {
                if wanted.split(' ').any(|wanted| wanted == event) {
                    let mut details = details;
                    details.insert("task".into(), json!(TaskOut::new(self.app, task.clone())));
                    self.push(conn, &id, event, &task.project_id, details)
                        .await?;
                }
            }
        }
        Ok(())
    }

    /// The events for someone who can see these.
    async fn events(
        &self,
        conn: &mut Conn,
        change: &Change,
        before: Option<&Task>,
        after: Option<&Task>,
    ) -> Result<Vec<(&'static str, Map<String, Value>)>> {
        let mut events = vec![];
        let Some(after) = after else {
            events.push(("task.deleted", Map::new()));
            return Ok(events);
        };
        if let Some(before) = before {
            let changes = differences(self.app, before, after);
            let event = if change.completed.is_some()
                || (before.completed_at.is_none() && after.completed_at.is_some())
            {
                Some("task.completed")
            } else if (change.completion_undone && !changes.is_empty())
                || (before.completed_at.is_some() && after.completed_at.is_none())
            {
                Some("task.reopened")
            } else {
                (!changes.is_empty()).then_some("task.changed")
            };
            if let Some(event) = event {
                events.push((event, Map::from_iter([("changes".into(), changes.into())])));
            }
        } else {
            events.push(("task.added", Map::new()));
        }
        if after.assignee_id.is_some()
            && before.is_none_or(|before| before.assignee_id != after.assignee_id)
        {
            events.push(("task.assigned", Map::new()));
        }
        // Otherwise they came along with the task.
        if before.is_some() {
            for comment in &change.comments {
                let text = |name: &str| comment[name].as_str().map(str::to_owned);
                let user_id = text("user_id");
                let user_name = match &user_id {
                    Some(id) => user_name(conn, id).await?,
                    None => None,
                };
                let comment = CommentOut {
                    id: text("id").unwrap_or_default(),
                    task_id: after.id.clone(),
                    user_id,
                    user_name,
                    content: text("content").unwrap_or_default(),
                    created_at: timestamp(comment["created_at"].as_i64().unwrap_or_default()),
                };
                let details = Map::from_iter([("comment".into(), json!(comment))]);
                events.push(("comment.added", details));
            }
        }
        Ok(events)
    }

    /// Say that many tasks changed, rather than which.
    pub async fn add_summary(
        &mut self,
        conn: &mut Conn,
        project_id: &str,
        count: usize,
    ) -> Result<()> {
        let watchers = self.watched.get(project_id).into_iter().flatten();
        let ids: Vec<String> = watchers.map(|watcher| watcher.id.clone()).collect();
        for id in ids {
            let details = Map::from_iter([("task_count".into(), json!(count))]);
            self.push(conn, &id, SUMMARY, project_id, details).await?;
        }
        Ok(())
    }

    async fn push(
        &mut self,
        conn: &mut Conn,
        webhook_id: &str,
        event: &str,
        project_id: &str,
        mut details: Map<String, Value>,
    ) -> Result<()> {
        let waiting = match self.waiting.get(webhook_id) {
            Some(waiting) => *waiting,
            None => {
                sqlx::query_scalar(
                    "SELECT COUNT(*) FROM webhook_deliveries
                     WHERE webhook_id = $1 AND finished_at IS NULL",
                )
                .bind(webhook_id)
                .fetch_one(&mut *conn)
                .await?
            }
        };
        self.waiting.insert(webhook_id.into(), waiting + 1);
        if waiting >= MAX_WAITING {
            // Skipping some would make those after it misleading.
            if waiting == MAX_WAITING {
                let problem = format!(
                    "Turned off as {MAX_WAITING} events were waiting. Later ones were not kept."
                );
                turn_off(conn, webhook_id, &problem).await?;
            }
            return Ok(());
        }
        let name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id = $1")
            .bind(project_id)
            .fetch_one(&mut *conn)
            .await?;
        details.insert("project".into(), json!({ "id": project_id, "name": name }));
        details.insert("user".into(), self.user.clone());
        let (event_id, payload) = payload(event, details);
        sqlx::query(
            "INSERT INTO webhook_deliveries (id, webhook_id, project_id, event_id, event, payload,
                created_at, attempts, next_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 0, $7)",
        )
        .bind(new_id())
        .bind(webhook_id)
        .bind(project_id)
        .bind(event_id)
        .bind(event)
        .bind(payload)
        .bind(now())
        .execute(conn)
        .await?;
        Ok(())
    }
}

/// What to send for an event, and its ID.
fn payload(event: &str, mut details: Map<String, Value>) -> (String, String) {
    let id = new_id();
    details.insert("version".into(), json!(1));
    details.insert("id".into(), json!(id));
    details.insert("type".into(), json!(event));
    details.insert("timestamp".into(), json!(timestamp(now())));
    (id, Value::Object(details).to_string())
}

async fn user_name(conn: &mut Conn, id: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar("SELECT name FROM users WHERE id = $1")
        .bind(id)
        .fetch_optional(conn)
        .await?)
}

/// Fields that changed, with what they were and are.
fn differences(app: &App, before: &Task, after: &Task) -> Map<String, Value> {
    let fields = |task: &Task| json!(TaskOut::new(app, task.clone()));
    let (before, after) = (fields(before), fields(after));
    let fields = after.as_object().into_iter().flatten();
    fields
        .filter(|(name, value)| *name != "comment_count" && before[name.as_str()] != **value)
        .map(|(name, to)| (name.clone(), json!({ "from": before[name], "to": to })))
        .collect()
}

/// Stop a webhook, and show its owner why.
pub async fn turn_off(conn: &mut Conn, id: &str, problem: &str) -> Result<()> {
    sqlx::query("UPDATE webhooks SET enabled = 0, problem = $1 WHERE id = $2")
        .bind(problem)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

// Managing webhooks.

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    name: String,
    url: String,
    secret: String,
    events: String,
    #[sqlx(try_from = "i64")]
    all_projects: Flag,
    #[sqlx(try_from = "i64")]
    enabled: Flag,
    problem: Option<String>,
    created_at: i64,
    waiting: i64,
}

const SELECT: &str = "SELECT w.id, w.name, w.url, w.secret, w.events, w.all_projects, w.enabled,
        w.problem, w.created_at, (SELECT COUNT(*) FROM webhook_deliveries d
            WHERE d.webhook_id = w.id AND d.finished_at IS NULL) AS waiting
     FROM webhooks w WHERE w.user_id = $1";

async fn find(conn: &mut Conn, user: &User, id: &str) -> Result<Row> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} AND w.id = $2")))
        .bind(&user.id)
        .bind(id)
        .fetch_optional(conn)
        .await?
        .ok_or_else(Error::not_found)
}

fn require_enabled(app: &App) -> Result<()> {
    if app.options().webhooks == Webhooks::Off {
        return Err(Error::forbidden("Webhooks are turned off on this server"));
    }
    Ok(())
}

pub async fn list(State(app): State<App>, user: User) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} ORDER BY w.id")))
        .bind(&user.id)
        .fetch_all(&mut *tx)
        .await?;
    let mut webhooks = vec![];
    for row in rows {
        let project_ids: Vec<String> =
            sqlx::query_scalar("SELECT project_id FROM webhook_projects WHERE webhook_id = $1")
                .bind(&row.id)
                .fetch_all(&mut *tx)
                .await?;
        let last: Option<(i64, Option<String>)> = sqlx::query_as(
            "SELECT finished_at, error FROM webhook_deliveries
             WHERE webhook_id = $1 AND finished_at IS NOT NULL
             ORDER BY finished_at DESC, id DESC LIMIT 1",
        )
        .bind(&row.id)
        .fetch_optional(&mut *tx)
        .await?;
        webhooks.push(json!({
            "id": row.id,
            "name": row.name,
            "url": row.url,
            "events": row.events.split(' ').collect::<Vec<_>>(),
            "project_ids": (!row.all_projects.0).then_some(project_ids),
            "enabled": row.enabled,
            "problem": row.problem,
            "created_at": row.created_at,
            "waiting": row.waiting,
            "last": last.map(|(at, error)| json!({ "at": at, "error": error })),
        }));
    }
    Ok(Json(json!({
        "allowed": app.options().webhooks != Webhooks::Off,
        // Whether addresses on the network of the server are fine.
        "local": delivery::allows_local(&app, user.is_admin.0),
        "webhooks": webhooks,
    })))
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Input {
    name: Option<String>,
    url: Option<String>,
    events: Option<BTreeSet<String>>,
    /// Only for these projects, or all of them when null.
    #[serde(deserialize_with = "nullable")]
    project_ids: Option<Option<BTreeSet<String>>>,
    enabled: Option<bool>,
}

fn new_secret() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("system randomness is available");
    format!(
        "{}{}",
        delivery::SECRET_PREFIX,
        BASE64_STANDARD.encode(bytes)
    )
}

/// Check and store the fields that are given.
async fn apply(app: &App, conn: &mut Conn, user: &User, id: &str, input: Input) -> Result<()> {
    if let Some(name) = input.name {
        sqlx::query("UPDATE webhooks SET name = $1 WHERE id = $2")
            .bind(clean_text(&name, "Name", 100)?)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    if let Some(url) = input.url {
        let url = delivery::check_url(&url, delivery::allows_local(app, user.is_admin.0))?;
        sqlx::query("UPDATE webhooks SET url = $1 WHERE id = $2")
            .bind(url)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    if let Some(events) = input.events {
        if let Some(unknown) = events.iter().find(|e| !EVENTS.contains(&e.as_str())) {
            return Err(Error::bad(format!("There is no event “{unknown}”")));
        }
        if events.is_empty() {
            return Err(Error::bad("Choose at least one event"));
        }
        let events: Vec<_> = events.into_iter().collect();
        sqlx::query("UPDATE webhooks SET events = $1 WHERE id = $2")
            .bind(events.join(" "))
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    if let Some(project_ids) = input.project_ids {
        if project_ids.as_ref().is_some_and(BTreeSet::is_empty) {
            return Err(Error::bad("Choose at least one project"));
        }
        sqlx::query("UPDATE webhooks SET all_projects = $1 WHERE id = $2")
            .bind(project_ids.is_none() as i64)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        sqlx::query("DELETE FROM webhook_projects WHERE webhook_id = $1")
            .bind(id)
            .execute(&mut *conn)
            .await?;
        for project_id in project_ids.iter().flatten() {
            require_member(conn, &user.id, project_id).await?;
            sqlx::query("INSERT INTO webhook_projects (webhook_id, project_id) VALUES ($1, $2)")
                .bind(id)
                .bind(project_id)
                .execute(&mut *conn)
                .await?;
        }
    }
    if let Some(enabled) = input.enabled {
        sqlx::query("UPDATE webhooks SET enabled = $1, failures = 0, problem = NULL WHERE id = $2")
            .bind(enabled as i64)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    // Something may have been fixed, so try again right away.
    sqlx::query(
        "UPDATE webhook_deliveries SET next_at = $1, attempts = 0
         WHERE webhook_id = $2 AND finished_at IS NULL",
    )
    .bind(now())
    .bind(id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The rest of an address can have secrets in it.
fn host_of(url: &str) -> String {
    let url = reqwest::Url::parse(url).ok();
    let host = url.as_ref().and_then(|url| url.host_str());
    host.unwrap_or("an unknown address").to_owned()
}

/// Create a webhook. This is the only time that its secret is shown.
pub async fn create(
    State(app): State<App>,
    user: User,
    Json(input): Json<Input>,
) -> Result<Json<Value>> {
    require_enabled(&app)?;
    if input.name.is_none() || input.url.is_none() || input.events.is_none() {
        return Err(Error::bad("A webhook needs a name, an address and events"));
    }
    let mut tx = app.write().await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM webhooks WHERE user_id = $1")
        .bind(&user.id)
        .fetch_one(&mut *tx)
        .await?;
    let max = user.at_most(app.options().max_webhooks, demo_accounts::MAX_WEBHOOKS);
    if !has_room(count, 1, max) {
        return Err(Error::bad("You have too many webhooks, delete some first"));
    }
    let (id, secret) = (new_id(), new_secret());
    sqlx::query(
        "INSERT INTO webhooks (id, user_id, name, url, secret, events, all_projects, enabled,
            failures, created_at)
         VALUES ($1, $2, '', '', $3, '', 1, 1, 0, $4)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(&secret)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    let host = input.url.as_deref().map(host_of).unwrap_or_default();
    apply(&app, &mut tx, &user, &id, input).await?;
    let action = format!("Created a webhook to {host}");
    audit::record(&mut tx, Area::Apps, &user.id, &action).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "secret": secret })))
}

pub async fn update(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<Input>,
) -> Result<StatusCode> {
    // Turning one off is always possible.
    if input.enabled != Some(false) {
        require_enabled(&app)?;
    }
    let mut tx = app.write().await?;
    find(&mut tx, &user, &id).await?;
    if let Some(url) = &input.url {
        let action = format!("Changed a webhook to {}", host_of(url));
        audit::record(&mut tx, Area::Apps, &user.id, &action).await?;
    }
    if input.project_ids.is_some() {
        let action = "Changed which projects a webhook is for";
        audit::record(&mut tx, Area::Apps, &user.id, action).await?;
    }
    apply(&app, &mut tx, &user, &id, input).await?;
    tx.commit().await?;
    app.webhooks.wake();
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut conn = app.db.acquire().await?;
    let done = sqlx::query("DELETE FROM webhooks WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(&user.id)
        .execute(&mut *conn)
        .await?;
    if done.rows_affected() > 0 {
        audit::record(&mut conn, Area::Apps, &user.id, "Deleted a webhook").await?;
    }
    drop(conn);
    Ok(StatusCode::NO_CONTENT)
}

/// Replace the secret. The previous one is no longer used from now on.
pub async fn renew_secret(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = app.write().await?;
    find(&mut tx, &user, &id).await?;
    let secret = new_secret();
    sqlx::query("UPDATE webhooks SET secret = $1 WHERE id = $2")
        .bind(&secret)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    let action = "Renewed the secret of a webhook";
    audit::record(&mut tx, Area::Apps, &user.id, action).await?;
    tx.commit().await?;
    Ok(Json(json!({ "secret": secret })))
}

/// Send something right away, and tell how that went. Also for webhooks that
/// are turned off.
pub async fn test(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    require_enabled(&app)?;
    // Without holding on to a connection while waiting for the response.
    let webhook = {
        let mut conn = app.db.acquire().await?;
        find(&mut conn, &user, &id).await?
    };
    let by = json!({ "id": user.id, "name": user.name });
    let details = Map::from_iter([("user".into(), by)]);
    let (event_id, payload) = payload("webhook.test", details);
    let local = delivery::allows_local(&app, user.is_admin.0);
    let outcome = app
        .webhooks
        .send_test(&webhook.url, &webhook.secret, local, &event_id, &payload)
        .await?;
    let error = match outcome {
        Outcome::Delivered => None,
        Outcome::Refused(error)
        | Outcome::Missing(error)
        | Outcome::Failed(error)
        | Outcome::Gone(error) => Some(error),
    };
    // Nothing happens when the webhook is gone by now.
    sqlx::query(
        "INSERT INTO webhook_deliveries (id, webhook_id, event_id, event, payload, created_at,
            attempts, next_at, finished_at, error)
         SELECT CAST($1 AS TEXT), id, CAST($2 AS TEXT), 'webhook.test', CAST($3 AS TEXT),
            CAST($4 AS BIGINT), 1, CAST($4 AS BIGINT), CAST($4 AS BIGINT), CAST($5 AS TEXT)
         FROM webhooks WHERE id = $6",
    )
    .bind(new_id())
    .bind(event_id)
    .bind(payload)
    .bind(now())
    .bind(&error)
    .bind(&id)
    .execute(&app.db)
    .await?;
    delivery::trim(&app, &id).await?;
    Ok(Json(json!({ "error": error })))
}

/// Recent deliveries, the latest first.
pub async fn deliveries(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<Json<Vec<Value>>> {
    type Delivery = (String, String, i64, i64, i64, Option<i64>, Option<String>);
    let mut tx = app.db.begin().await?;
    find(&mut tx, &user, &id).await?;
    let rows: Vec<Delivery> = sqlx::query_as(
        "SELECT id, event, created_at, attempts, next_at, finished_at, error
         FROM webhook_deliveries WHERE webhook_id = $1 ORDER BY id DESC LIMIT 100",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;
    let rows = rows.into_iter().map(
        |(id, event, created_at, attempts, next_at, finished_at, error)| {
            json!({
                "id": id,
                "event": event,
                "created_at": created_at,
                "attempts": attempts,
                "next_at": next_at,
                "finished_at": finished_at,
                "error": error,
            })
        },
    );
    Ok(Json(rows.collect()))
}

/// Send something once more, or right away when it is still waiting.
pub async fn resend(
    State(app): State<App>,
    user: User,
    Path((id, delivery_id)): Path<(String, String)>,
) -> Result<StatusCode> {
    require_enabled(&app)?;
    let mut tx = app.write().await?;
    if !find(&mut tx, &user, &id).await?.enabled.0 {
        return Err(Error::bad("Turn the webhook on first"));
    }
    let finished_at: Option<i64> = sqlx::query_scalar(
        "SELECT finished_at FROM webhook_deliveries WHERE id = $1 AND webhook_id = $2",
    )
    .bind(&delivery_id)
    .bind(&id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Error::not_found)?;
    if finished_at.is_some() {
        sqlx::query(
            "INSERT INTO webhook_deliveries (id, webhook_id, project_id, event_id, event, payload,
                created_at, attempts, next_at)
             SELECT CAST($1 AS TEXT), webhook_id, project_id, event_id, event, payload,
                CAST($2 AS BIGINT), 0, CAST($2 AS BIGINT)
             FROM webhook_deliveries WHERE id = $3",
        )
        .bind(new_id())
        .bind(now())
        .bind(&delivery_id)
        .execute(&mut *tx)
        .await?;
    }
    // They are sent in order, so don't let an earlier one keep it waiting.
    sqlx::query(
        "UPDATE webhook_deliveries SET next_at = $1 WHERE webhook_id = $2 AND finished_at IS NULL",
    )
    .bind(now())
    .bind(&id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    app.webhooks.wake();
    Ok(StatusCode::NO_CONTENT)
}
