//! Notifications that arrive while the app is closed: when a task is due, and
//! optionally when someone assigns a task or comments. They go to browsers, see
//! `push.rs`, to ntfy, https://ntfy.sh, and by email, see `mail.rs`.
//!
//! What to send waits in the database, one row for each place. That way it
//! survives a restart, and nothing is held up by a service that is slow.
//! Users choose the addresses for the first two, so the rules for webhooks apply
//! to those as well.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::Arc,
    time::Duration,
};

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
};
use chrono::DateTime;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{sync::Notify, task::JoinSet};

use crate::{
    App,
    audit::{self, Area},
    auth::{Settings, User, cookie, hash_token},
    changes::{Actor, Change},
    config::Webhooks,
    db::{Conn, DAY_MS, Flag, new_id, now},
    delivery::{Outcome, allows_local, check_url},
    error::{Error, Result},
    mail, push, waiting,
};

const MINUTE_MS: i64 = 60_000;
/// Reminders that are later than this are of no use, such as after the server
/// was off for a while. The app itself does the same.
const LATE_MS: i64 = 60 * MINUTE_MS;
/// Wait a moment with what isn't urgent, for things that happen together.
const GATHER_MS: i64 = 3000;
/// Nobody wants an email for every single thing.
const GATHER_EMAIL_MS: i64 = MINUTE_MS;
/// Emails for one person in an hour. Nobody checked that the address is theirs.
const MAX_EMAILS: u32 = 30;
/// More than this at once are sent as one.
const MAX_SEPARATE: usize = 5;
/// How long to wait after each attempt, in seconds. The last one repeats.
const RETRY_AFTER: [i64; 5] = [10, 30, 120, 600, 1800];
const MAX_SENDING: usize = 32;
/// So that slow services of one user don't keep others waiting.
const MAX_SENDING_PER_USER: usize = 3;
/// Browsers that someone can have. More than this means that old ones are gone.
const MAX_BROWSERS: i64 = 20;

#[derive(Clone, Default)]
pub struct Wake(Arc<Notify>);

impl Wake {
    /// There may be something to send.
    pub fn wake(&self) {
        self.0.notify_one();
    }
}

/// Something to tell.
struct Message {
    title: String,
    body: String,
    /// What opens when it is clicked.
    task: Option<String>,
    /// Replaces an earlier one with the same tag.
    tag: String,
    urgent: bool,
}

/// Where notifications go.
#[derive(sqlx::FromRow)]
struct Target {
    kind: String,
    url: String,
    secret: String,
    user_id: String,
    #[sqlx(try_from = "i64")]
    is_admin: Flag,
    #[sqlx(try_from = "String")]
    settings: Settings,
    problem: Option<String>,
}

/// Those that can be used now. A browser has to be signed in.
const SELECT_TARGET: &str =
    "SELECT n.kind, n.url, n.secret, n.user_id, n.problem, u.is_admin, u.settings
     FROM notify_targets n JOIN users u ON u.id = n.user_id AND u.disabled = 0
     LEFT JOIN sessions s ON s.token_hash = n.session_hash
     WHERE (n.kind <> 'push' OR s.expires_at > $1)";

fn is_on(app: &App) -> bool {
    let options = app.options();
    (options.webhooks != Webhooks::Off || app.mail.enabled()) && !options.maintenance
}

/// Whether this server sends anything that way.
fn is_allowed(app: &App, channel: &str) -> bool {
    match channel {
        "email" => app.mail.enabled(),
        _ => app.options().webhooks != Webhooks::Off,
    }
}

/// Whether someone wants to know about this. The app has the same defaults.
fn wants(settings: &Settings, kind: &str) -> bool {
    match kind {
        "due" => settings.flag("notify_due").unwrap_or(true),
        "assigned" => settings.flag("notify_assigned").unwrap_or(false),
        _ => settings.flag("notify_comments").unwrap_or(false),
    }
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let short: String = text.chars().take(max - 1).collect();
    short.trim_end().to_owned() + "…"
}

/// Something for the queue.
struct Entry<'a> {
    user_id: &'a str,
    task_id: &'a str,
    comment_id: Option<&'a str>,
    kind: &'a str,
    title: String,
    body: String,
    due: Option<&'a str>,
}

async fn add(conn: &mut Conn, entry: Entry<'_>) -> Result<()> {
    let targets: Vec<(String, String)> =
        sqlx::query_as("SELECT id, kind FROM notify_targets WHERE user_id = $1 ORDER BY id")
            .bind(entry.user_id)
            .fetch_all(&mut *conn)
            .await?;
    let now = now();
    for (target, channel) in targets {
        let wait = match (entry.kind, channel.as_str()) {
            ("due", _) => 0,
            (_, "email") => GATHER_EMAIL_MS,
            _ => GATHER_MS,
        };
        sqlx::query(
            "INSERT INTO notify_queue (id, target_id, task_id, comment_id, kind, title, body, due,
                created_at, attempts, next_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 0, $10)",
        )
        .bind(new_id())
        .bind(target)
        .bind(entry.task_id)
        .bind(entry.comment_id)
        .bind(entry.kind)
        .bind(shorten(&entry.title, 200))
        .bind(shorten(&entry.body, 500))
        .bind(entry.due)
        .bind(now)
        .bind(now + wait)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

// What people do.

/// Queue what others want to know about these changes, see `changes.rs`.
pub async fn queue(app: &App, conn: &mut Conn, actor: &Actor, changes: &[Change]) -> Result<()> {
    if !is_on(app) {
        return Ok(());
    }
    let by = actor.user_id.as_deref();
    let mut found = vec![];
    for change in changes {
        let Some(task) = &change.after else { continue };
        let before = change.before.as_ref();
        let assignee = task.assignee_id.as_deref();
        if let Some(to) = assignee
            && Some(to) != by
            && task.completed_at.is_none()
            // Goes back to who had it.
            && !change.completion_undone
            && match before {
                Some(before) => before.assignee_id.as_deref() != assignee,
                // Not when it comes back from the trash.
                None => task.created_at > now() - MINUTE_MS,
            }
        {
            found.push((to, "assigned", change, None));
        }
        // Otherwise they came along with the task.
        if before.is_some() {
            for comment in &change.comments {
                let author = comment["user_id"].as_str();
                let mine: BTreeSet<_> = [assignee, task.created_by.as_deref()].into();
                let mine = mine.into_iter().flatten().filter(|id| Some(*id) != author);
                found.extend(mine.map(|to| (to, "comment", change, Some(comment))));
            }
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let people: Vec<(String, String)> = sqlx::query_as(
        "SELECT id, settings FROM users
         WHERE disabled = 0 AND id IN (SELECT user_id FROM notify_targets)",
    )
    .fetch_all(&mut *conn)
    .await?;
    let people: HashMap<_, _> = people
        .into_iter()
        .map(|(id, settings)| (id, Settings::from(settings)))
        .collect();
    let mut name = actor.guest.clone().filter(|name| !name.is_empty());
    if let Some(id) = by {
        name = sqlx::query_scalar("SELECT name FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    }
    let name = name.as_deref().unwrap_or("Someone");
    for (user_id, kind, change, comment) in found {
        let settings = people.get(user_id);
        let (Some(task), true) = (
            &change.after,
            settings.is_some_and(|settings| wants(settings, kind)),
        ) else {
            continue;
        };
        let (title, body) = match comment {
            Some(comment) => (
                format!("{name} on “{}”", shorten(&task.content, 120)),
                comment["content"].as_str().unwrap_or_default().to_owned(),
            ),
            None if change.completed.is_some() => ("It's your turn".into(), task.content.clone()),
            None => (format!("Assigned to you by {name}"), task.content.clone()),
        };
        let entry = Entry {
            user_id,
            task_id: &change.id,
            comment_id: comment.and_then(|comment| comment["id"].as_str()),
            kind,
            title,
            body,
            due: None,
        };
        add(conn, entry).await?;
    }
    Ok(())
}

// Reminders.

/// A task with a time that someone may want to know about.
#[derive(sqlx::FromRow)]
struct Due {
    user_id: String,
    id: String,
    content: String,
    due: String,
    project: String,
    #[sqlx(try_from = "i64")]
    is_inbox: Flag,
}

impl App {
    /// Queue reminders for what is due by now, and wasn't at the last check.
    /// Then look at the whole queue again.
    pub async fn queue_reminders(&self) -> Result<()> {
        let done = self.find_reminders().await;
        self.notifications.wake();
        done
    }

    async fn find_reminders(&self) -> Result<()> {
        if !is_on(self) {
            return Ok(());
        }
        let mut tx = self.write().await?;
        let until = now();
        let last: i64 = sqlx::query_scalar("SELECT checked_at FROM notify_server WHERE id = 1")
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query("UPDATE notify_server SET checked_at = $1 WHERE id = 1")
            .bind(until)
            .execute(&mut *tx)
            .await?;
        // Nothing is known the first time.
        let since = if last == 0 { until - MINUTE_MS } else { last };
        let since = since.clamp(until - LATE_MS, until);
        // What the clock of someone said back then, and says now.
        let local = |settings: &Settings, at: i64| {
            let at = settings.local(DateTime::from_timestamp_millis(at).unwrap_or_default());
            at.format("%Y-%m-%dT%H:%M").to_string()
        };
        let people: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, settings FROM users
             WHERE disabled = 0 AND id IN (SELECT user_id FROM notify_targets)",
        )
        .fetch_all(&mut *tx)
        .await?;
        let people: HashMap<_, _> = people
            .into_iter()
            .map(|(id, settings)| (id, Settings::from(settings)))
            .filter(|(_, settings)| wants(settings, "due"))
            .map(|(id, settings)| {
                let window = (local(&settings, since), local(&settings, until));
                (id, (settings, window))
            })
            .collect();
        let first = people.values().map(|(_, (since, _))| since).min();
        let last = people.values().map(|(_, (_, until))| until).max();
        let (Some(first), Some(last)) = (first, last) else {
            tx.commit().await?;
            return Ok(());
        };
        // The same tasks as in web/src/lib/reminders.svelte.ts.
        let tasks: Vec<Due> = sqlx::query_as(
            "SELECT m.user_id, t.id, t.content, t.due_date || 'T' || t.due_time AS due,
                p.name AS project, p.is_inbox
             FROM tasks t JOIN projects p ON p.id = t.project_id AND p.archived = 0
             JOIN project_members m ON m.project_id = t.project_id
             WHERE t.completed_at IS NULL AND t.due_time IS NOT NULL
                AND t.due_date >= $1 AND t.due_date <= $2
                AND t.due_date || 'T' || t.due_time > $3 AND t.due_date || 'T' || t.due_time <= $4
                AND (t.assignee_id IS NULL OR t.assignee_id = m.user_id)
                AND m.user_id IN (SELECT user_id FROM notify_targets)
             ORDER BY due, t.priority, t.id",
        )
        .bind(&first[..10])
        .bind(&last[..10])
        .bind(first)
        .bind(last)
        .fetch_all(&mut *tx)
        .await?;
        let mut waiting: HashMap<String, HashSet<String>> = HashMap::new();
        if tasks.is_empty() {
            tx.commit().await?;
            return Ok(());
        }
        for task in tasks {
            let Some((settings, (since, until))) = people.get(&task.user_id) else {
                continue;
            };
            if !(*since < task.due && task.due <= *until) {
                continue;
            }
            if !waiting.contains_key(&task.user_id) {
                let hidden = waiting::hidden(&mut tx, &task.user_id, &until[..10]).await?;
                waiting.insert(task.user_id.clone(), hidden);
            }
            if waiting[&task.user_id].contains(&task.id) {
                continue;
            }
            // Clocks go back sometimes, and tasks can be reopened.
            let new = sqlx::query(
                "INSERT INTO notify_reminded (user_id, task_id, due, at) VALUES ($1, $2, $3, $4)
                 ON CONFLICT DO NOTHING",
            )
            .bind(&task.user_id)
            .bind(&task.id)
            .bind(&task.due)
            .bind(now())
            .execute(&mut *tx)
            .await?;
            if new.rows_affected() == 0 {
                continue;
            }
            let mut body = format_time(&task.due[11..], settings);
            if !task.is_inbox.0 {
                body += &format!(" · {}", task.project);
            }
            let entry = Entry {
                user_id: &task.user_id,
                task_id: &task.id,
                comment_id: None,
                kind: "due",
                title: task.content,
                body,
                due: Some(&task.due),
            };
            add(&mut tx, entry).await?;
        }
        tx.commit().await?;
        Ok(())
    }
}

/// A time as the user wants to see it.
fn format_time(time: &str, settings: &Settings) -> String {
    let parsed = chrono::NaiveTime::parse_from_str(time, "%H:%M");
    match parsed {
        Ok(time) if settings.text("time_format") == Some("12") => {
            time.format("%-I:%M %p").to_string()
        }
        _ => time.to_owned(),
    }
}

// Sending.

/// What is in the queue for one place.
#[derive(sqlx::FromRow)]
struct Queued {
    id: String,
    task_id: String,
    content: String,
    kind: String,
    title: String,
    body: String,
    attempts: i64,
}

/// Turn what waits into messages, along with the rows that they are for.
fn compose(rows: Vec<Queued>) -> Vec<(Message, Vec<Queued>)> {
    let mut kinds: BTreeMap<String, Vec<Queued>> = BTreeMap::new();
    for row in rows {
        kinds.entry(row.kind.clone()).or_default().push(row);
    }
    let mut messages = vec![];
    for (kind, rows) in kinds {
        let urgent = kind == "due";
        if rows.len() > MAX_SEPARATE {
            let count = rows.len();
            let title = match kind.as_str() {
                "due" => format!("{count} tasks are due"),
                "assigned" => format!("{count} tasks were assigned to you"),
                _ => format!("{count} new comments"),
            };
            let mut names: Vec<String> = vec![];
            for row in &rows {
                let name = shorten(&row.content, 80);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            let more = names.len().saturating_sub(10);
            names.truncate(10);
            if more > 0 {
                names.push(format!("and {more} more"));
            }
            let message = Message {
                title,
                body: names.join("\n"),
                task: None,
                tag: rows[0].id.clone(),
                urgent,
            };
            messages.push((message, rows));
            continue;
        }
        for row in rows {
            let message = Message {
                title: row.title.clone(),
                body: row.body.clone(),
                task: Some(row.task_id.clone()),
                // The app uses the ID of the task for reminders as well.
                tag: if urgent { &row.task_id } else { &row.id }.clone(),
                urgent,
            };
            messages.push((message, vec![row]));
        }
    }
    messages
}

impl App {
    /// Send notifications until the server stops.
    pub async fn send_notifications(self) {
        let mut sending = JoinSet::new();
        // The places that are busy, with their user.
        let mut busy: HashMap<String, String> = HashMap::new();
        let mut checked = 0;
        while !self.shutdown.is_cancelled() {
            let minute = now() / MINUTE_MS;
            if minute != checked {
                match self.queue_reminders().await {
                    Ok(()) => checked = minute,
                    Err(error) => {
                        tracing::warn!("failed to check which tasks are due: {error:?}");
                        tokio::time::sleep(Duration::from_secs(5)).await;
                    }
                }
            }
            let next_minute = (minute + 1) * MINUTE_MS;
            let next_at = match self.start_notifying(&mut sending, &mut busy).await {
                Ok(next_at) => next_at.map_or(next_minute, |at| at.min(next_minute)),
                Err(error) => {
                    tracing::warn!("failed to read the queue for notifications: {error:?}");
                    now() + 10_000
                }
            };
            let wait = Duration::from_millis((next_at - now()).clamp(10, MINUTE_MS) as u64);
            tokio::select! {
                _ = self.shutdown.cancelled() => {}
                _ = self.notifications.0.notified() => {}
                _ = tokio::time::sleep(wait) => {}
                Some(done) = sending.join_next() => match done {
                    Ok(id) => { busy.remove(&id); }
                    // Sending panicked, and it isn't known for which.
                    Err(_) => {
                        sending.abort_all();
                        while sending.join_next().await.is_some() {}
                        busy.clear();
                        tokio::time::sleep(Duration::from_secs(10)).await;
                    }
                },
            }
        }
        // What doesn't finish is sent again after starting.
        let finish = async { while sending.join_next().await.is_some() {} };
        let _ = tokio::time::timeout(Duration::from_secs(3), finish).await;
    }

    /// Start what can be sent now. Returns when there is more to do.
    async fn start_notifying(
        &self,
        sending: &mut JoinSet<String>,
        busy: &mut HashMap<String, String>,
    ) -> Result<Option<i64>> {
        if !is_on(self) {
            return Ok(None);
        }
        let queue: Vec<(String, String, String, i64)> = sqlx::query_as(
            "SELECT n.id, n.user_id, n.kind, q.at FROM notify_targets n
             JOIN (SELECT target_id, MIN(next_at) AS at FROM notify_queue GROUP BY target_id) q
                ON q.target_id = n.id
             ORDER BY q.at",
        )
        .fetch_all(&self.db)
        .await?;
        for (id, user_id, channel, at) in queue {
            if busy.contains_key(&id) || !is_allowed(self, &channel) {
                continue;
            }
            if at > now() {
                return Ok(Some(at));
            }
            // These are looked at again as soon as another one is done.
            let of_user = busy.values().filter(|user| **user == user_id).count();
            if of_user >= MAX_SENDING_PER_USER {
                continue;
            }
            if busy.len() >= MAX_SENDING {
                break;
            }
            busy.insert(id.clone(), user_id);
            let app = self.clone();
            sending.spawn(async move {
                if let Err(error) = app.notify(&id).await {
                    tracing::warn!("failed to update the queue for notifications: {error:?}");
                    // Don't keep sending the same thing in the meantime.
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
                id
            });
        }
        Ok(None)
    }

    /// Send what waits for one place, as far as it still matters.
    async fn notify(&self, target_id: &str) -> Result<()> {
        let started = now();
        let Some((target, rows)) = self.take_queued(target_id, started).await? else {
            return Ok(());
        };
        let local = allows_local(self, target.is_admin.0);
        for (message, rows) in compose(rows) {
            // No connection is held on to here.
            let problem = match self.send_message(&target, local, &message).await? {
                Outcome::Delivered => None,
                Outcome::Gone(_) => {
                    // The browser was reset, or doesn't want these anymore.
                    sqlx::query("DELETE FROM notify_targets WHERE id = $1")
                        .bind(target_id)
                        .execute(&self.db)
                        .await?;
                    return Ok(());
                }
                Outcome::Refused(problem) | Outcome::Missing(problem) => Some(problem),
                Outcome::Failed(problem) => {
                    let attempt = (rows[0].attempts as usize).min(RETRY_AFTER.len() - 1);
                    let mut tx = self.db.begin().await?;
                    // The others would have the same problem now.
                    sqlx::query(
                        "UPDATE notify_queue SET attempts = attempts + 1, next_at = $1
                         WHERE target_id = $2 AND next_at <= $3",
                    )
                    .bind(now() + RETRY_AFTER[attempt] * 1000)
                    .bind(target_id)
                    .bind(started)
                    .execute(&mut *tx)
                    .await?;
                    set_problem(&mut tx, target_id, Some(&problem)).await?;
                    tx.commit().await?;
                    return Ok(());
                }
            };
            let mut tx = self.db.begin().await?;
            for row in &rows {
                sqlx::query("DELETE FROM notify_queue WHERE id = $1")
                    .bind(&row.id)
                    .execute(&mut *tx)
                    .await?;
            }
            if problem.is_some() || target.problem.is_some() {
                set_problem(&mut tx, target_id, problem.as_deref()).await?;
            }
            tx.commit().await?;
        }
        Ok(())
    }

    /// Read what waits for one place, and forget what no longer matters: the
    /// task may be done by now, or access to it may have ended.
    async fn take_queued(
        &self,
        target_id: &str,
        until: i64,
    ) -> Result<Option<(Target, Vec<Queued>)>> {
        let mut tx = self.db.begin().await?;
        let target: Option<Target> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_TARGET} AND n.id = $2"
        )))
        .bind(now())
        .bind(target_id)
        .fetch_optional(&mut *tx)
        .await?;
        let mut rows: Vec<Queued> = vec![];
        if let Some(target) = &target {
            rows = sqlx::query_as(
                "SELECT q.id, q.task_id, q.kind, q.title, q.body, q.attempts, t.content
                 FROM notify_queue q JOIN tasks t ON t.id = q.task_id
                 JOIN projects p ON p.id = t.project_id AND p.archived = 0
                 JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
                 WHERE q.target_id = $2 AND q.next_at <= $3
                    AND (q.kind = 'comment' OR t.completed_at IS NULL)
                    AND (q.kind <> 'assigned' OR t.assignee_id = m.user_id)
                    AND (q.kind <> 'due' OR (q.due = t.due_date || 'T' || t.due_time
                        AND (t.assignee_id IS NULL OR t.assignee_id = m.user_id)))
                    AND q.created_at > (CASE q.kind WHEN 'due' THEN $4 ELSE $5 END)
                 ORDER BY q.id",
            )
            .bind(&target.user_id)
            .bind(target_id)
            .bind(until)
            .bind(until - LATE_MS)
            .bind(until - DAY_MS)
            .fetch_all(&mut *tx)
            .await?;
            if rows.iter().any(|row| row.kind == "due") {
                let today = target.settings.now().format("%Y-%m-%d").to_string();
                let waiting = waiting::hidden(&mut tx, &target.user_id, &today).await?;
                rows.retain(|row| row.kind != "due" || !waiting.contains(&row.task_id));
            }
            rows.retain(|row| wants(&target.settings, &row.kind));
        }
        let keep: HashSet<_> = rows.iter().map(|row| row.id.as_str()).collect();
        let all: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM notify_queue WHERE target_id = $1 AND next_at <= $2",
        )
        .bind(target_id)
        .bind(until)
        .fetch_all(&mut *tx)
        .await?;
        for id in all.iter().filter(|id| !keep.contains(id.as_str())) {
            sqlx::query("DELETE FROM notify_queue WHERE id = $1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(target.map(|target| (target, rows)))
    }

    async fn send_message(
        &self,
        target: &Target,
        local: bool,
        message: &Message,
    ) -> Result<Outcome> {
        // This is the only place that knows how each channel sends. Whatever
        // has a row in notify_targets takes part in all the rest.
        match target.kind.as_str() {
            "ntfy" => {
                self.send_ntfy(&target.url, &target.secret, local, message)
                    .await
            }
            "push" => self.send_push(target, local, message).await,
            "email" => self.send_email(target, message).await,
            kind => Ok(Outcome::Refused(format!("Unknown channel {kind}"))),
        }
    }

    async fn send_email(&self, target: &Target, message: &Message) -> Result<Outcome> {
        let key = format!("mail notify {}", target.user_id);
        if self.guests.check(key, MAX_EMAILS, 60 * MINUTE_MS).is_err() {
            // By then there are more, which go into a single one.
            let problem = "There were too many in an hour, so the rest comes later";
            return Ok(Outcome::Failed(problem.into()));
        }
        let to: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
            .bind(&target.user_id)
            .fetch_one(&self.db)
            .await?;
        let text = format!(
            "{}\n{}\n\nYou can turn off these emails in the settings, under Reminders.",
            message.title, message.body
        );
        let link = self.link(message);
        Ok(
            match self
                .mail
                .send(&to, &message.title, &text, Some(&link))
                .await
            {
                Ok(()) => Outcome::Delivered,
                Err(error) => {
                    tracing::warn!("failed to mail a notification: {error:#}");
                    // The details are for administrators.
                    let text = "The mail server didn't accept it".to_owned();
                    if mail::is_final(&error) {
                        Outcome::Refused(text)
                    } else {
                        Outcome::Failed(text)
                    }
                }
            },
        )
    }

    /// Where a message leads to.
    fn link(&self, message: &Message) -> String {
        let site = &self.config.public_url;
        match &message.task {
            Some(id) => format!("{site}/today?task={id}"),
            None => format!("{site}/"),
        }
    }

    async fn send_push(&self, target: &Target, local: bool, message: &Message) -> Result<Outcome> {
        let (key, secret) = target.secret.split_once(' ').unwrap_or_default();
        let own = self.push_key().await?;
        let text = json!({
            "title": message.title,
            "body": message.body,
            "task": message.task,
            "tag": message.tag,
        });
        let body = push::Receiver::new(key, secret)?.encrypt(&text.to_string())?;
        // For the service to contact, in case something is wrong.
        let contact = Some(self.config.public_url.as_str()).filter(|url| url.starts_with("https:"));
        let authorization = push::authorization(&own, &target.url, contact, now() / 1000)?;
        let (ttl, urgency) = if message.urgent {
            (LATE_MS / 1000, "high")
        } else {
            (DAY_MS / 1000, "normal")
        };
        let outcome = self.webhooks.post(&target.url, local, |request| {
            request
                .header(header::AUTHORIZATION, authorization)
                .header(header::CONTENT_TYPE, "application/octet-stream")
                .header(header::CONTENT_ENCODING, "aes128gcm")
                .header("ttl", ttl)
                .header("urgency", urgency)
                .body(body)
        });
        Ok(match outcome.await {
            // What services say about a browser that they no longer know.
            Outcome::Missing(text) => Outcome::Gone(text),
            outcome => outcome,
        })
    }

    async fn send_ntfy(
        &self,
        url: &str,
        token: &str,
        local: bool,
        message: &Message,
    ) -> Result<Outcome> {
        let (server, topic) = split_topic(url)?;
        let mut body = json!({
            "topic": topic,
            "title": message.title,
            "message": message.body,
            "click": self.link(message),
        });
        if message.urgent {
            body["tags"] = json!(["alarm_clock"]);
        }
        let outcome = self.webhooks.post(&server, local, |request| {
            let request = request
                .header(header::CONTENT_TYPE, "application/json")
                .body(body.to_string());
            if token.is_empty() {
                request
            } else {
                request.bearer_auth(token)
            }
        });
        Ok(outcome.await)
    }

    /// The key that push services know this server by.
    async fn push_key(&self) -> Result<p256::SecretKey> {
        let mut conn = self.db.acquire().await?;
        let read = "SELECT push_key FROM notify_server WHERE id = 1";
        let mut text: String = sqlx::query_scalar(read).fetch_one(&mut *conn).await?;
        if text.is_empty() {
            // Someone else may do this at the same time.
            sqlx::query("UPDATE notify_server SET push_key = $1 WHERE id = 1 AND push_key = ''")
                .bind(push::key_to_text(&push::new_key()))
                .execute(&mut *conn)
                .await?;
            text = sqlx::query_scalar(read).fetch_one(&mut *conn).await?;
        }
        Ok(push::key_from_text(&text)?)
    }
}

async fn set_problem(conn: &mut Conn, id: &str, problem: Option<&str>) -> Result<()> {
    sqlx::query("UPDATE notify_targets SET problem = $1 WHERE id = $2")
        .bind(problem)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

// Settings.

/// The address of the server and the topic, which is the last part.
fn split_topic(url: &str) -> Result<(String, String)> {
    let invalid =
        || Error::bad("The address must end with a topic, such as https://ntfy.sh/my-tasks");
    let mut url = reqwest::Url::parse(url).map_err(|_| invalid())?;
    url.set_query(None);
    url.set_fragment(None);
    let path = url.path().trim_end_matches('/').to_owned();
    let (rest, topic) = path.rsplit_once('/').ok_or_else(invalid)?;
    let is_valid = |letter: char| letter.is_ascii_alphanumeric() || "-_".contains(letter);
    if topic.is_empty() || topic.len() > 64 || !topic.chars().all(is_valid) {
        return Err(invalid());
    }
    url.set_path(&format!("{rest}/"));
    Ok((url.into(), topic.to_owned()))
}

fn require_on(app: &App) -> Result<()> {
    if app.options().webhooks == Webhooks::Off {
        return Err(Error::forbidden(
            "Notifications are turned off on this server",
        ));
    }
    Ok(())
}

pub async fn show(State(app): State<App>, user: User) -> Result<Json<Value>> {
    let key = push::public_text(&app.push_key().await?);
    let ntfy = find_ntfy(&mut *app.db.acquire().await?, &user.id).await?;
    // Whether it is on, and the problem.
    let email: Option<Option<String>> = sqlx::query_scalar(
        "SELECT problem FROM notify_targets WHERE user_id = $1 AND kind = 'email'",
    )
    .bind(&user.id)
    .fetch_optional(&app.db)
    .await?;
    let browsers: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM notify_targets WHERE user_id = $1 AND kind = 'push'",
    )
    .bind(&user.id)
    .fetch_one(&app.db)
    .await?;
    Ok(Json(json!({
        "allowed": app.options().webhooks != Webhooks::Off,
        // Whether addresses on the network of the server can be used.
        "local": allows_local(&app, user.is_admin.0),
        "push_key": key,
        "browsers": browsers,
        // Missing when the server can't send email.
        "email": app.mail.enabled().then(|| json!({
            "address": user.email,
            "on": email.is_some(),
            "problem": email.flatten(),
        })),
        "ntfy": ntfy.map(|(url, token, problem)| json!({
            "url": url,
            "has_token": !token.is_empty(),
            "problem": problem,
        })),
    })))
}

/// The address, token and problem.
async fn find_ntfy(
    conn: &mut Conn,
    user_id: &str,
) -> Result<Option<(String, String, Option<String>)>> {
    Ok(sqlx::query_as(
        "SELECT url, secret, problem FROM notify_targets WHERE user_id = $1 AND kind = 'ntfy'",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?)
}

#[derive(Deserialize)]
pub struct NtfyInput {
    url: String,
    /// Stays what it was when left out. Empty for none.
    token: Option<String>,
}

pub async fn save_ntfy(
    State(app): State<App>,
    user: User,
    Json(input): Json<NtfyInput>,
) -> Result<StatusCode> {
    require_on(&app)?;
    let url = check_url(&input.url, allows_local(&app, user.is_admin.0))?;
    let (server, _) = split_topic(&url)?;
    let token = input.token.map(|token| token.trim().to_owned());
    if let Some(token) = &token
        && (token.len() > 500 || !token.chars().all(|letter| letter.is_ascii_graphic()))
    {
        return Err(Error::bad("This is not a valid access token"));
    }
    let mut tx = app.write().await?;
    let current = find_ntfy(&mut tx, &user.id).await?;
    // Never tell a token to another server than it was meant for.
    let kept = current
        .as_ref()
        .filter(|(url, ..)| split_topic(url).is_ok_and(|(current, _)| current == server))
        .map(|(_, token, _)| token.clone());
    let token = token.or(kept).unwrap_or_default();
    if current.is_some() {
        sqlx::query(
            "UPDATE notify_targets SET url = $1, secret = $2, problem = NULL
             WHERE user_id = $3 AND kind = 'ntfy'",
        )
        .bind(&url)
        .bind(&token)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "INSERT INTO notify_targets (id, user_id, kind, url, secret, created_at)
             VALUES ($1, $2, 'ntfy', $3, $4, $5)",
        )
        .bind(new_id())
        .bind(&user.id)
        .bind(&url)
        .bind(&token)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    }
    let host = reqwest::Url::parse(&url).ok();
    let host = host.as_ref().and_then(|url| url.host_str());
    let action = format!("Sends notifications to {}", host.unwrap_or("ntfy"));
    audit::record(&mut tx, Area::Apps, &user.id, &action).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_ntfy(State(app): State<App>, user: User) -> Result<StatusCode> {
    sqlx::query("DELETE FROM notify_targets WHERE user_id = $1 AND kind = 'ntfy'")
        .bind(&user.id)
        .execute(&app.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Send something right away, and tell how that went.
pub async fn test_ntfy(State(app): State<App>, user: User) -> Result<Json<Value>> {
    require_on(&app)?;
    let ntfy = find_ntfy(&mut *app.db.acquire().await?, &user.id).await?;
    let (url, token, _) = ntfy.ok_or_else(Error::not_found)?;
    let message = Message {
        title: "It works".into(),
        body: "This is where your reminders will show up.".into(),
        task: None,
        tag: "test".into(),
        urgent: false,
    };
    let _permit = app.webhooks.reserve_test()?;
    let local = allows_local(&app, user.is_admin.0);
    let error = match app.send_ntfy(&url, &token, local, &message).await? {
        Outcome::Delivered => None,
        Outcome::Refused(error)
        | Outcome::Missing(error)
        | Outcome::Failed(error)
        | Outcome::Gone(error) => Some(error),
    };
    sqlx::query("UPDATE notify_targets SET problem = $1 WHERE user_id = $2 AND kind = 'ntfy'")
        .bind(&error)
        .bind(&user.id)
        .execute(&app.db)
        .await?;
    Ok(Json(json!({ "error": error })))
}

/// Send notifications to the address of the account.
pub async fn save_email(State(app): State<App>, user: User) -> Result<StatusCode> {
    if !app.mail.enabled() {
        return Err(Error::bad("Email isn't set up on this server"));
    }
    let mut tx = app.write().await?;
    sqlx::query(
        "INSERT INTO notify_targets (id, user_id, kind, url, secret, created_at)
         SELECT $1, $2, 'email', '', '', $3 WHERE NOT EXISTS (
            SELECT 1 FROM notify_targets WHERE user_id = $2 AND kind = 'email')",
    )
    .bind(new_id())
    .bind(&user.id)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_email(State(app): State<App>, user: User) -> Result<StatusCode> {
    sqlx::query("DELETE FROM notify_targets WHERE user_id = $1 AND kind = 'email'")
        .bind(&user.id)
        .execute(&app.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct PushInput {
    endpoint: String,
    p256dh: String,
    auth: String,
}

/// Send notifications to this browser too. The app repeats this whenever it
/// opens, as browsers can change the address.
pub async fn save_push(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
    Json(input): Json<PushInput>,
) -> Result<StatusCode> {
    require_on(&app)?;
    let local = allows_local(&app, user.is_admin.0);
    let url = check_url(&input.endpoint, local)?;
    if push::Receiver::new(&input.p256dh, &input.auth).is_err() {
        return Err(Error::bad("This browser gave a key that can't be used"));
    }
    let session = cookie(&headers, "session").map(|token| hash_token(&token));
    let mut tx = app.write().await?;
    let done = sqlx::query(
        "UPDATE notify_targets SET secret = $1, session_hash = $2
         WHERE url = $3 AND user_id = $4 AND kind = 'push'",
    )
    .bind(format!("{} {}", input.p256dh, input.auth))
    .bind(&session)
    .bind(&url)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        // Someone else may have used this browser before, or this session had
        // another address.
        sqlx::query(
            "DELETE FROM notify_targets WHERE kind = 'push' AND (url = $1 OR session_hash = $2)",
        )
        .bind(&url)
        .bind(&session)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO notify_targets (id, user_id, kind, url, secret, session_hash, created_at)
             VALUES ($1, $2, 'push', $3, $4, $5, $6)",
        )
        .bind(new_id())
        .bind(&user.id)
        .bind(&url)
        .bind(format!("{} {}", input.p256dh, input.auth))
        .bind(&session)
        .bind(now())
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "DELETE FROM notify_targets WHERE user_id = $1 AND kind = 'push' AND id NOT IN (
                SELECT id FROM notify_targets WHERE user_id = $1 AND kind = 'push'
                ORDER BY id DESC LIMIT $2)",
        )
        .bind(&user.id)
        .bind(MAX_BROWSERS)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stop sending to this browser.
pub async fn delete_push(
    State(app): State<App>,
    _user: User,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let session = cookie(&headers, "session").map(|token| hash_token(&token));
    sqlx::query("DELETE FROM notify_targets WHERE kind = 'push' AND session_hash = $1")
        .bind(session)
        .execute(&app.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_topic() {
        let split = |url: &str| split_topic(url).ok();
        let is = |server: &str, topic: &str| Some((server.to_owned(), topic.to_owned()));
        assert_eq!(
            split("https://ntfy.sh/tasks"),
            is("https://ntfy.sh/", "tasks")
        );
        assert_eq!(
            split("http://a.lan:80/b/My_t-1/?x=1#y"),
            is("http://a.lan/b/", "My_t-1")
        );
        for url in [
            "https://ntfy.sh",
            "https://ntfy.sh/",
            "https://ntfy.sh/a b",
            "https://ntfy.sh/a.b",
        ] {
            assert_eq!(split(url), None, "{url}");
        }
    }

    #[test]
    fn combines_what_is_too_much() {
        let rows = |count: usize| -> Vec<_> {
            (0..count)
                .map(|i| Queued {
                    id: format!("{i}"),
                    task_id: format!("task {i}"),
                    content: format!("Task {i}"),
                    kind: "due".into(),
                    title: format!("Task {i}"),
                    body: "9:00".into(),
                    attempts: 0,
                })
                .collect()
        };
        assert_eq!(compose(rows(5)).len(), 5);
        let one = compose(rows(12));
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].0.title, "12 tasks are due");
        assert!(one[0].0.body.ends_with("Task 9\nand 2 more"));
        assert_eq!(one[0].1.len(), 12);
    }
}
