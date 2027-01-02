//! Notifications that arrive while the app is closed: when a task is due, and
//! optionally an overview of the day, or when someone assigns a task or
//! comments. They go to browsers, see
//! `push.rs`, to ntfy, https://ntfy.sh, and by email, see `mail.rs`.
//!
//! What to send waits in the database, one row for each place. That way it
//! survives a restart, and nothing is held up by a service that is slow.
//! Users choose the addresses for the first two, so the rules for webhooks apply
//! to those as well.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::Html,
};
use chrono::{DateTime, Datelike};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{sync::Notify, task::JoinSet};

use crate::{
    App,
    audit::{self, Area},
    auth::{Settings, User, cookie, hash_token, random_token},
    changes::{Actor, Change},
    config::Webhooks,
    db::{Conn, DAY_MS, Flag, new_id, now},
    delivery::{Outcome, allows_local, check_url},
    demo_accounts,
    error::{Error, Result},
    mail::{self, Accent, Letter},
    notices, projects, push, tasks, waiting,
};

const MINUTE_MS: i64 = 60_000;
const CLOCK: &str = "%Y-%m-%dT%H:%M";
/// Reminders that are later than this are of no use, such as after the server
/// was off for a while. The app itself does the same.
const LATE_MS: i64 = 60 * MINUTE_MS;
/// An overview is of use for longer, as long as it's still the same day.
const LATE_OVERVIEW_MS: i64 = 6 * 60 * MINUTE_MS;
/// For who doesn't choose. The app has the same default.
const OVERVIEW_AT: &str = "08:00";
/// How long "In an hour" in a notification puts it off.
const LATER_MS: i64 = 60 * MINUTE_MS;
/// Lines of an overview, also when there is enough room.
const MAX_LINES: usize = 8;
const MAX_LINES_EMAIL: usize = 50;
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
pub struct Wake(Arc<Notify>, Arc<Mutex<HashMap<String, Settings>>>);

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
    /// When that is due, for a reminder that can be answered.
    due: Option<String>,
    /// Those that it's about when there are several, and how many it left out.
    tasks: Vec<String>,
    more: usize,
    /// What this is, for a title that says who did something.
    kind: String,
    /// Or else this page.
    page: String,
    /// Replaces an earlier one with the same tag.
    tag: String,
    urgent: bool,
}

/// Where notifications go.
#[derive(sqlx::FromRow)]
struct Target {
    id: String,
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
    "SELECT n.id, n.kind, n.url, n.secret, n.user_id, n.problem, u.is_admin, u.settings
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
        // Someone has to do something about it.
        "sync" | "problem" => true,
        "overview" => settings.flag("notify_overview").unwrap_or(false),
        "assigned" | "added" | "owner" => settings.flag("notify_assigned").unwrap_or(false),
        _ => settings.flag("notify_comments").unwrap_or(false),
    }
}

/// How many minutes before a task is due someone wants to know, at most a day.
fn minutes_before(settings: &Settings) -> i64 {
    let minutes = settings.number("notify_before").unwrap_or(0);
    minutes.clamp(0, 24 * 60)
}

/// What the clock of someone says at a moment, like the date and time of tasks.
fn clock(settings: &Settings, at: i64) -> String {
    let at = settings.local(DateTime::from_timestamp_millis(at).unwrap_or_default());
    at.format(CLOCK).to_string()
}

/// The same for some minutes later. An hour is really an hour when the clocks
/// change, but a day later it is the same time.
fn clock_after(settings: &Settings, at: i64, minutes: i64) -> String {
    let days = minutes / (24 * 60);
    let at = at + (minutes - days * 24 * 60) * MINUTE_MS;
    let at = settings.local(DateTime::from_timestamp_millis(at).unwrap_or_default());
    (at + chrono::Duration::days(days))
        .format(CLOCK)
        .to_string()
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let short: String = text.chars().take(max - 1).collect();
    short.trim_end().to_owned() + "…"
}

/// Text without the signs of Markdown, as notifications can't show what those mean.
/// Knows what people use most, see `web/src/lib/prose.ts` for all of it.
fn plain(text: &str) -> String {
    // Looking for pairs in a whole book takes too long.
    if text.len() > 8_000 {
        return text.to_owned();
    }
    let lines = text
        .lines()
        .filter(|line| !line.trim_start().starts_with("```"));
    let lines = lines.map(|line| {
        let title = line.trim_start_matches('#');
        let depth = line.len() - title.len();
        let line = match title.strip_prefix(' ') {
            Some(title) if (1..=6).contains(&depth) => title,
            _ => line.strip_prefix("> ").unwrap_or(line),
        };
        plain_line(line)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// What a task is called, for where its name can't have links and such.
pub fn plain_name(content: &str) -> String {
    plain_line(content)
}

fn plain_line(line: &str) -> String {
    let is_letter = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
    let mut out = String::new();
    let mut rest = line;
    'next: while let Some(first) = rest.chars().next() {
        if first == '\\' && rest[1..].starts_with(|next: char| "\\`*_~[]#>+.)-".contains(next)) {
            out += &rest[1..2];
            rest = &rest[2..];
            continue;
        }
        if first == '['
            && let Some((name, after)) = rest[1..].split_once("](")
            && (after.starts_with("https://") || after.starts_with("http://"))
            && let Some((_, after)) = after.split_once(')')
        {
            out += &plain_line(name);
            rest = after;
            continue;
        }
        for sign in ["`", "***", "**", "__", "~~", "*", "_"] {
            let Some(inner) = rest.strip_prefix(sign) else {
                continue;
            };
            // Only these can start and end halfway a word.
            let anywhere = matches!(sign, "`" | "**" | "~~");
            let starts = anywhere || !is_letter(out.chars().next_back());
            let ends = inner.match_indices(sign).map(|(at, _)| at);
            for end in ends.filter(|&end| starts && end > 0) {
                let (text, after) = (&inner[..end], &inner[end + sign.len()..]);
                let tight = !text.starts_with(' ') && !text.ends_with(' ');
                if sign != "`" && (!tight || !anywhere && is_letter(after.chars().next())) {
                    continue;
                }
                out += &if sign == "`" {
                    text.to_owned()
                } else {
                    plain_line(text)
                };
                rest = after;
                continue 'next;
            }
            // Not a pair, so these are what they are. Along with those that follow,
            // which would look like the start of one.
            let inner = inner.trim_start_matches(&sign[..1]);
            out += &rest[..rest.len() - inner.len()];
            rest = inner;
            continue 'next;
        }
        out.push(first);
        rest = &rest[first.len_utf8()..];
    }
    out
}

/// Something for the queue.
struct Entry<'a> {
    user_id: &'a str,
    task_id: Option<&'a str>,
    comment_id: Option<&'a str>,
    /// If it's about a project instead of a task.
    project_id: Option<&'a str>,
    kind: &'a str,
    title: String,
    body: String,
    due: Option<&'a str>,
    /// When to send it, if not soon.
    at: Option<i64>,
}

async fn add(conn: &mut Conn, entry: Entry<'_>) -> Result<()> {
    let targets: Vec<(String, String)> =
        sqlx::query_as("SELECT id, kind FROM notify_targets WHERE user_id = $1 ORDER BY id")
            .bind(entry.user_id)
            .fetch_all(&mut *conn)
            .await?;
    let now = entry.at.unwrap_or_else(now);
    for (target, channel) in targets {
        // Administrators get another email about these, see `problems.rs`.
        if entry.kind == "problem" && channel == "email" {
            continue;
        }
        let wait = match (entry.kind, channel.as_str()) {
            ("due" | "overview" | "sync" | "problem", _) => 0,
            (_, "email") => GATHER_EMAIL_MS,
            _ => GATHER_MS,
        };
        // Someone may change their mind a few times.
        if entry.kind == "assigned" {
            sqlx::query(
                "DELETE FROM notify_queue WHERE target_id = $1 AND task_id = $2 AND kind = 'assigned'",
            )
            .bind(&target)
            .bind(entry.task_id)
            .execute(&mut *conn)
            .await?;
        }
        sqlx::query(
            "INSERT INTO notify_queue (id, target_id, task_id, comment_id, kind, title, body, due,
                created_at, attempts, next_at, project_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 0, $10, $11)",
        )
        .bind(new_id())
        .bind(&target)
        .bind(entry.task_id)
        .bind(entry.comment_id)
        .bind(entry.kind)
        .bind(shorten(&entry.title, 200))
        .bind(shorten(&entry.body, 500))
        .bind(entry.due)
        .bind(now)
        .bind(now + wait)
        .bind(entry.project_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Tell someone that they were 'added' to a project, or became its 'owner'.
pub async fn about_project(
    app: &App,
    conn: &mut Conn,
    kind: &str,
    project_id: &str,
    to: &str,
    by: &crate::auth::User,
) -> Result<()> {
    forget_project(conn, project_id, to).await?;
    let new = notices::New {
        user_id: to,
        kind,
        project_id: Some(project_id),
        actor_id: Some(&by.id),
        actor: Some(&by.name),
        ..Default::default()
    };
    notices::add(conn, new).await?;
    if !is_on(app) {
        return Ok(());
    }
    let entry = Entry {
        user_id: to,
        task_id: None,
        comment_id: None,
        project_id: Some(project_id),
        kind,
        title: match kind {
            "owner" => format!("{} made you the owner of a project", by.name),
            _ => format!("{} added you to a project", by.name),
        },
        // The name can change until it's sent.
        body: String::new(),
        due: None,
        at: None,
    };
    add(conn, entry).await
}

/// Only the last thing that happened to someone in a project matters.
pub async fn forget_project(conn: &mut Conn, project_id: &str, user_id: &str) -> Result<()> {
    sqlx::query(
        "DELETE FROM notices WHERE project_id = $1 AND user_id = $2 AND kind IN ('added', 'owner')",
    )
    .bind(project_id)
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM notify_queue WHERE project_id = $1
            AND target_id IN (SELECT id FROM notify_targets WHERE user_id = $2)",
    )
    .bind(project_id)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// Something stopped working, and only this person can do something about it. There
/// is no setting for these, as nobody would notice otherwise.
pub struct Problem<'a> {
    /// 'sync', 'sync_off' or 'problem' for the whole server.
    pub kind: &'a str,
    /// To take it away once it's solved.
    pub name: &'a str,
    pub title: &'a str,
    pub text: &'a str,
}

/// Tell someone in the panel and on all their devices.
pub async fn tell_problem(
    app: &App,
    conn: &mut Conn,
    user_id: &str,
    problem: Problem<'_>,
) -> Result<()> {
    let Problem {
        kind,
        name,
        title,
        text,
    } = problem;
    // Only the latest matters.
    notices::solved(conn, user_id, name).await?;
    let inbox = projects::inbox_id(conn, user_id).await?;
    let new = notices::New {
        user_id,
        kind,
        project_id: Some(&inbox),
        // The app has its own titles for the others.
        body: match kind {
            "problem" => format!("{title}\n{text}"),
            _ => text.to_owned(),
        },
        problem: Some(name),
        ..Default::default()
    };
    notices::add(conn, new).await?;
    if !is_on(app) {
        return Ok(());
    }
    let entry = Entry {
        user_id,
        task_id: None,
        comment_id: None,
        project_id: None,
        kind: if kind == "problem" { kind } else { "sync" },
        title: title.to_owned(),
        body: text.to_owned(),
        due: None,
        at: None,
    };
    add(conn, entry).await
}

/// Where to mail someone about a problem that they have to do something about, when
/// they don't get notifications by email. There is no setting for these.
pub async fn address_without_email(
    app: &App,
    conn: &mut Conn,
    user_id: &str,
) -> Result<Option<String>> {
    if !app.mail.enabled() {
        return Ok(None);
    }
    let to = sqlx::query_scalar(
        "SELECT email FROM users WHERE id = $1 AND disabled = 0 AND demo_until IS NULL
            AND NOT EXISTS
            (SELECT 1 FROM notify_targets WHERE user_id = $1 AND kind = 'email')",
    )
    .bind(user_id)
    .fetch_optional(conn)
    .await?;
    Ok(to)
}

/// Mail this without keeping anyone waiting, and try again if that fails.
pub fn mail_sync_problem(
    app: &App,
    to: String,
    title: &'static str,
    problem: &str,
    details: Vec<(&'static str, String)>,
    path: &str,
) {
    let (app, text) = (app.clone(), tell_nothing_syncs(problem));
    let link = format!("{}{path}", app.config.public_url);
    tokio::spawn(async move {
        for wait in [0, 30, 300, 1800] {
            tokio::select! {
                _ = app.shutdown.cancelled() => return,
                _ = tokio::time::sleep(Duration::from_secs(wait)) => {}
            }
            let letter = Letter {
                subject: title,
                title: Some(title),
                text: &text,
                details: details.clone(),
                button: Some(("Open settings", &link)),
                accent: Accent::named(&app.options().accent),
                ..Letter::default()
            };
            match app.mail.send_letter(&to, &letter).await {
                Ok(()) => return,
                Err(error) => {
                    tracing::warn!("failed to mail about a problem: {error:#}");
                    if mail::is_final(&error) {
                        return;
                    }
                }
            }
        }
    });
}

// What people do.

/// Add what others want to know about these changes to their panel, and queue it
/// for their devices. See `changes.rs`.
pub async fn queue(app: &App, conn: &mut Conn, actor: &Actor, changes: &[Change]) -> Result<()> {
    notices::settle(conn, changes).await?;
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
                None if actor.sync.is_some() => task.created_at > now() - 60 * MINUTE_MS,
                // Made while it was offline too, whatever the time was then.
                None => !actor.brings_back,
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
    // Who gets something on a device, if the server sends anything.
    let mut people: HashMap<&str, Option<Settings>> = HashMap::new();
    for (user_id, ..) in &found {
        if people.contains_key(user_id) {
            continue;
        }
        let settings: Option<String> = sqlx::query_scalar(
            "SELECT settings FROM users WHERE disabled = 0 AND id = $1
                AND id IN (SELECT user_id FROM notify_targets)",
        )
        .bind(*user_id)
        .fetch_optional(&mut *conn)
        .await?;
        let settings = settings.filter(|_| is_on(app)).map(Settings::from);
        people.insert(user_id, settings);
    }
    let mut name = actor.guest.clone().filter(|name| !name.is_empty());
    if let Some(id) = by {
        name = sqlx::query_scalar("SELECT name FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    }
    let name = name.as_deref().unwrap_or("Someone");
    for (user_id, kind, change, comment) in found {
        let Some(task) = &change.after else { continue };
        let comment_id = comment.and_then(|comment| comment["id"].as_str());
        let text = comment.and_then(|comment| comment["content"].as_str());
        let notice = notices::New {
            user_id,
            kind: match kind {
                "assigned" if change.completed.is_some() => "turn",
                _ => kind,
            },
            task_id: Some(&change.id),
            comment_id,
            actor_id: by,
            actor: Some(name),
            body: shorten(text.unwrap_or_default(), 300),
            ..Default::default()
        };
        notices::add(conn, notice).await?;
        let settings = people.get(user_id).and_then(Option::as_ref);
        if !settings.is_some_and(|settings| wants(settings, kind)) {
            continue;
        }
        let (title, body) = match comment {
            Some(comment) => (
                format!("{name} on “{}”", shorten(&plain_name(&task.content), 120)),
                plain(comment["content"].as_str().unwrap_or_default()),
            ),
            None if change.completed.is_some() => {
                ("It's your turn".into(), plain_name(&task.content))
            }
            None => (
                format!("Assigned to you by {name}"),
                plain_name(&task.content),
            ),
        };
        let entry = Entry {
            user_id,
            task_id: Some(&change.id),
            comment_id,
            project_id: None,
            kind,
            title,
            body,
            due: None,
            at: None,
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
    due: String,
}

/// People by ID. What is due after the first moment, up to the second, needs a
/// reminder.
type Windows = HashMap<String, (Settings, (String, String))>;

impl App {
    /// Queue reminders for what is due by now, and wasn't at the last check.
    /// Then look at the whole queue again.
    pub async fn queue_reminders(&self) -> Result<()> {
        let done = self.find_reminders().await;
        self.notifications.wake();
        done
    }

    async fn find_reminders(&self) -> Result<()> {
        if self.options().maintenance {
            return Ok(());
        }
        let sends = is_on(self);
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
        // Whoever may have something due now, in any timezone, or gets an overview.
        let day = |days: i64| {
            let at = DateTime::from_timestamp_millis(until + days * DAY_MS).unwrap_or_default();
            at.format("%Y-%m-%d").to_string()
        };
        let people: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, settings FROM users WHERE disabled = 0
                AND (id IN (SELECT user_id FROM notify_targets) OR id IN (
                    SELECT m.user_id FROM tasks t JOIN project_members m ON m.project_id = t.project_id
                    WHERE t.completed_at IS NULL AND t.due_time IS NOT NULL
                        AND t.due_date >= $1 AND t.due_date <= $2))",
        )
        .bind(day(-2))
        .bind(day(3))
        .fetch_all(&mut *tx)
        .await?;
        let overviews_since = since.clamp(until - LATE_OVERVIEW_MS, until);
        let since = since.clamp(until - LATE_MS, until);
        // By how many minutes before it's due they want to know, as that keeps
        // what to look through small.
        let mut groups: BTreeMap<i64, Windows> = BTreeMap::new();
        let mut checked = self.notifications.1.lock().unwrap().clone();
        for (id, settings) in people {
            let settings = Settings::from(settings);
            // What the clock skips when someone goes to another timezone still
            // needs a reminder.
            let before = checked.insert(id.clone(), settings.clone());
            let before = before.unwrap_or_else(|| settings.clone());
            let from = |at: i64, minutes: i64| {
                clock_after(&settings, at, minutes).min(clock_after(&before, at, minutes))
            };
            if sends && wants(&settings, "overview") {
                let since = from(overviews_since, 0);
                queue_overview(&mut tx, &id, &settings, since, until).await?;
            }
            if !wants(&settings, "due") {
                continue;
            }
            // Also at the time itself, for what was added too late to know
            // about it earlier.
            for minutes in BTreeSet::from([0, minutes_before(&settings)]) {
                let window = (from(since, minutes), clock_after(&settings, until, minutes));
                let group = groups.entry(minutes).or_default();
                group.insert(id.clone(), (settings.clone(), window));
            }
        }
        let mut told = HashSet::new();
        for people in groups.values() {
            told.extend(queue_due(&mut tx, people, until, sends).await?);
        }
        tx.commit().await?;
        if !told.is_empty() {
            self.hub.notify(told);
        }
        *self.notifications.1.lock().unwrap() = checked;
        Ok(())
    }
}

/// Queue the overview of the day when it's time for that.
async fn queue_overview(
    conn: &mut Conn,
    user_id: &str,
    settings: &Settings,
    since: String,
    until: i64,
) -> Result<()> {
    let until = clock(settings, until);
    let time = settings.text("notify_overview_at");
    let time = time.filter(|time| chrono::NaiveTime::parse_from_str(time, "%H:%M").is_ok());
    let due = format!("{}T{}", &until[..10], time.unwrap_or(OVERVIEW_AT));
    if !(since < due && due <= until) {
        return Ok(());
    }
    // Clocks go back sometimes.
    let new = sqlx::query(
        "INSERT INTO notify_overviews (user_id, due) VALUES ($1, $2)
         ON CONFLICT (user_id) DO UPDATE SET due = excluded.due WHERE notify_overviews.due <> excluded.due",
    )
    .bind(user_id)
    .bind(&due)
    .execute(&mut *conn)
    .await?;
    if new.rows_affected() == 0 {
        return Ok(());
    }
    // What is in it is only looked up when it's sent.
    let entry = Entry {
        project_id: None,
        user_id,
        task_id: None,
        comment_id: None,
        kind: "overview",
        title: String::new(),
        body: String::new(),
        due: Some(&due),
        at: None,
    };
    add(conn, entry).await
}

/// Queue reminders for what is due in the time that was checked for each.
/// Returns who has something new.
async fn queue_due(
    conn: &mut Conn,
    people: &Windows,
    now_ms: i64,
    sends: bool,
) -> Result<HashSet<String>> {
    let mut told = HashSet::new();
    let first = people.values().map(|(_, (since, _))| since).min();
    let last = people.values().map(|(_, (_, until))| until).max();
    let (Some(first), Some(last)) = (first, last) else {
        return Ok(told);
    };
    // The same tasks as in web/src/lib/reminders.svelte.ts.
    let tasks: Vec<Due> = sqlx::query_as(
        "SELECT m.user_id, t.id, t.due_date || 'T' || t.due_time AS due
         FROM tasks t JOIN projects p ON p.id = t.project_id AND p.archived = 0 AND p.editing IS NULL
         JOIN project_members m ON m.project_id = t.project_id
         WHERE t.completed_at IS NULL AND t.due_time IS NOT NULL
            AND t.due_date >= $1 AND t.due_date <= $2
            AND t.due_date || 'T' || t.due_time > $3 AND t.due_date || 'T' || t.due_time <= $4
            AND (t.assignee_id IS NULL OR t.assignee_id = m.user_id)
         ORDER BY due, t.priority, t.id",
    )
    .bind(&first[..10])
    .bind(&last[..10])
    .bind(first)
    .bind(last)
    .fetch_all(&mut *conn)
    .await?;
    let mut waiting: HashMap<String, HashSet<String>> = HashMap::new();
    for task in tasks {
        let Some((settings, (since, until))) = people.get(&task.user_id) else {
            continue;
        };
        if !(*since < task.due && task.due <= *until) {
            continue;
        }
        if !waiting.contains_key(&task.user_id) {
            let today = &clock(settings, now_ms)[..10];
            let hidden = waiting::hidden(conn, &task.user_id, today).await?;
            waiting.insert(task.user_id.clone(), hidden);
        }
        if waiting[&task.user_id].contains(&task.id) {
            continue;
        }
        // Clocks go back sometimes, tasks can be reopened, and most of them had
        // one before they were due.
        let new = sqlx::query(
            "INSERT INTO notify_reminded (user_id, task_id, due, at) VALUES ($1, $2, $3, $4)
             ON CONFLICT DO NOTHING",
        )
        .bind(&task.user_id)
        .bind(&task.id)
        .bind(&task.due)
        .bind(now())
        .execute(&mut *conn)
        .await?;
        if new.rows_affected() == 0 {
            continue;
        }
        let notice = notices::New {
            user_id: &task.user_id,
            kind: "due",
            task_id: Some(&task.id),
            due: Some(&task.due),
            ..Default::default()
        };
        notices::add(conn, notice).await?;
        if sends {
            add(conn, reminder(&task.user_id, &task.id, &task.due, None)).await?;
        }
        told.insert(task.user_id);
    }
    Ok(told)
}

/// What it says is only looked up when it's sent.
fn reminder<'a>(user_id: &'a str, task_id: &'a str, due: &'a str, at: Option<i64>) -> Entry<'a> {
    Entry {
        project_id: None,
        user_id,
        task_id: Some(task_id),
        comment_id: None,
        kind: "due",
        title: String::new(),
        body: String::new(),
        due: Some(due),
        at,
    }
}

/// When a task is due, for someone whose clock says `now`.
fn describe_due(due: &str, now: &str, settings: &Settings) -> String {
    let time = format_time(&due[11..], settings);
    let date = |text: &str| chrono::NaiveDate::parse_from_str(&text[..10], "%Y-%m-%d");
    let (Ok(day), Ok(today)) = (date(due), date(now)) else {
        return time;
    };
    match (day - today).num_days() {
        0 => time,
        1 => format!("Tomorrow at {time}"),
        -1 => format!("Yesterday at {time}"),
        _ => format!("{} at {time}", day.format("%A %-d %B")),
    }
}

/// Why syncing stopped, and what that means.
fn tell_nothing_syncs(problem: &str) -> String {
    let problem = problem.trim_end_matches('.');
    format!("{problem}.\n\nNew changes are not synced from now on, until this is solved.")
}

/// Such as "Tomorrow", for someone whose clock says `now`.
fn describe_day(date: &str, now: &str) -> String {
    let read = |text: &str| chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d");
    let (Ok(day), Ok(today)) = (read(date), read(&now[..10])) else {
        return date.to_owned();
    };
    match (day - today).num_days() {
        0 => "Today".into(),
        1 => "Tomorrow".into(),
        -1 => "Yesterday".into(),
        _ if day.year() == today.year() => day.format("%A %-d %B").to_string(),
        _ => day.format("%A %-d %B %Y").to_string(),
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
    /// Missing for an overview, and for something that stopped working.
    task_id: Option<String>,
    project_id: Option<String>,
    content: String,
    kind: String,
    title: String,
    body: String,
    due: Option<String>,
    attempts: i64,
    /// Of an overview, and how many it left out.
    #[sqlx(skip)]
    tasks: Vec<String>,
    #[sqlx(skip)]
    more: usize,
}

/// The same, with what is needed to describe a reminder.
#[derive(sqlx::FromRow)]
struct QueuedTask {
    #[sqlx(flatten)]
    row: Queued,
    project: String,
    #[sqlx(try_from = "i64")]
    is_inbox: Flag,
}

impl QueuedTask {
    fn describe(self, now: &str, settings: &Settings) -> Queued {
        let mut row = self.row;
        // These may have changed since.
        row.body = match row.kind.as_str() {
            "assigned" => shorten(&plain_name(&row.content), 500),
            _ => shorten(&row.body, 500),
        };
        if let Some(due) = row.due.as_deref().filter(|_| row.kind == "due") {
            row.title = shorten(&plain_name(&row.content), 200);
            row.body = describe_due(due, now, settings);
            if !self.is_inbox.0 {
                row.body += &format!(" · {}", self.project);
            }
        }
        row
    }
}

/// The overview that waits for one place, as things are now. Nothing when
/// there is nothing to do, or when it's about another day by now.
async fn read_overview(
    conn: &mut Conn,
    target: &Target,
    target_id: &str,
    until: i64,
    now: &str,
) -> Result<Option<Queued>> {
    let today = &now[..10];
    let waits: Option<(String, i64)> = sqlx::query_as(
        "SELECT id, attempts FROM notify_queue
         WHERE target_id = $1 AND next_at <= $2 AND kind = 'overview' AND due >= $3
         ORDER BY id DESC LIMIT 1",
    )
    .bind(target_id)
    .bind(until)
    .bind(today)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, attempts)) = waits else {
        return Ok(None);
    };
    // The same as on the page for today, apart from what isn't urgent.
    let tasks: Vec<(String, String, String, Option<String>, i64)> = sqlx::query_as(
        "SELECT t.id, t.content, t.due_date, t.due_time,
            CASE WHEN t.due_date < $2 AND COALESCE(t.recurrence, '') NOT LIKE '%FLEX=1%'
                THEN CAST(1 AS BIGINT) ELSE CAST(0 AS BIGINT) END AS overdue
         FROM tasks t JOIN projects p ON p.id = t.project_id AND p.archived = 0 AND p.editing IS NULL
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         WHERE t.completed_at IS NULL AND t.due_date <= $2
            AND (t.assignee_id IS NULL OR t.assignee_id = m.user_id)
         ORDER BY overdue, t.due_date DESC, COALESCE(t.due_time, '99'), t.priority, t.position, t.id",
    )
    .bind(&target.user_id)
    .bind(today)
    .fetch_all(&mut *conn)
    .await?;
    let waiting = waiting::hidden(conn, &target.user_id, today).await?;
    let tasks = tasks.iter().filter(|(id, ..)| !waiting.contains(id));
    let (late, new): (Vec<_>, Vec<_>) = tasks.partition(|(.., overdue)| *overdue == 1);
    let count = |count: usize| match count {
        1 => "1 task".to_owned(),
        count => format!("{count} tasks"),
    };
    let title = match (new.len(), late.len()) {
        (0, 0) => return Ok(None),
        (0, late) => format!("{} overdue", count(late)),
        (new, 0) => format!("{} for today", count(new)),
        (new, late) => format!("{} for today, {late} overdue", count(new)),
    };
    let max = match target.kind.as_str() {
        "email" => MAX_LINES_EMAIL,
        _ => MAX_LINES,
    };
    let all = new.len() + late.len();
    let shown: Vec<_> = new.into_iter().chain(late).take(max).collect();
    let ids = shown.iter().map(|(id, ..)| id.clone()).collect();
    let mut lines: Vec<String> = shown
        .into_iter()
        .map(|(_, content, date, time, overdue)| {
            let content = shorten(&plain_name(content), 80);
            match time {
                _ if *overdue == 1 => format!("{content} · overdue"),
                Some(time) if date == today => {
                    format!("{} {content}", format_time(time, &target.settings))
                }
                _ => content,
            }
        })
        .collect();
    if all > max {
        lines.push(format!("and {} more", all - max));
    }
    Ok(Some(Queued {
        id,
        task_id: None,
        project_id: None,
        content: String::new(),
        kind: "overview".into(),
        title,
        body: lines.join("\n"),
        due: None,
        attempts,
        tasks: ids,
        more: all.saturating_sub(max),
    }))
}

/// Turn what waits into messages, along with the rows that they are for. The
/// clock of who gets them says `now`.
fn compose(rows: Vec<Queued>, now: &str) -> Vec<(Message, Vec<Queued>)> {
    let mut kinds: BTreeMap<String, Vec<Queued>> = BTreeMap::new();
    for row in rows {
        kinds.entry(row.kind.clone()).or_default().push(row);
    }
    let mut messages = vec![];
    for (kind, rows) in kinds {
        let urgent = kind == "due";
        let page = match kind.as_str() {
            "due" | "overview" => "/today",
            "sync" => "/settings/data",
            "problem" => "/admin",
            _ => "/",
        };
        if rows.len() > MAX_SEPARATE
            && !["sync", "problem", "added", "owner"].contains(&kind.as_str())
        {
            let count = rows.len();
            let later = |row: &Queued| row.due.as_deref().is_some_and(|due| due > now);
            let title = match kind.as_str() {
                "due" if rows.iter().any(later) => format!("{count} tasks are due soon"),
                "due" => format!("{count} tasks are due"),
                "assigned" => format!("{count} tasks were assigned to you"),
                _ => format!("{count} new comments"),
            };
            let mut names: Vec<String> = vec![];
            let mut tasks: Vec<String> = vec![];
            for id in rows.iter().filter_map(|row| row.task_id.as_ref()) {
                if !tasks.contains(id) {
                    tasks.push(id.clone());
                }
            }
            let left_out = tasks.len().saturating_sub(MAX_LINES_EMAIL);
            tasks.truncate(MAX_LINES_EMAIL);
            for row in &rows {
                let name = shorten(&plain_name(&row.content), 80);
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
                due: None,
                tasks,
                more: left_out,
                kind,
                page: page.to_owned(),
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
                task: row.task_id.clone(),
                due: row.due.clone().filter(|_| urgent),
                tasks: row.tasks.clone(),
                more: row.more,
                kind: row.kind.clone(),
                page: match &row.project_id {
                    Some(id) => format!("/project/{id}"),
                    None => page.to_owned(),
                },
                // The app uses the ID of the task for reminders as well.
                tag: row
                    .task_id
                    .clone()
                    .filter(|_| urgent)
                    .unwrap_or_else(|| row.id.clone()),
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
        let clock = clock(&target.settings, started);
        for (message, rows) in compose(rows, &clock) {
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
        // First, as others can add more in the meantime.
        let all: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM notify_queue WHERE target_id = $1 AND next_at <= $2",
        )
        .bind(target_id)
        .bind(until)
        .fetch_all(&mut *tx)
        .await?;
        let target: Option<Target> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_TARGET} AND n.id = $2"
        )))
        .bind(now())
        .bind(target_id)
        .fetch_optional(&mut *tx)
        .await?;
        let mut rows: Vec<Queued> = vec![];
        if let Some(target) = &target {
            let found: Vec<QueuedTask> = sqlx::query_as(
                "SELECT q.id, q.task_id, q.project_id, q.kind, q.title, COALESCE(c.content, q.body) AS body, q.due, q.attempts, t.content,
                    COALESCE(m.own_name, p.name) AS project, p.is_inbox
                 FROM notify_queue q JOIN tasks t ON t.id = q.task_id
                 LEFT JOIN comments c ON c.id = q.comment_id
                 JOIN projects p ON p.id = t.project_id AND p.archived = 0 AND p.editing IS NULL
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
            let now = clock(&target.settings, until);
            rows = found
                .into_iter()
                .map(|row| row.describe(&now, &target.settings))
                .collect();
            if rows.iter().any(|row| row.kind == "due") {
                let waiting = waiting::hidden(&mut tx, &target.user_id, &now[..10]).await?;
                let is_waiting =
                    |row: &Queued| row.task_id.as_ref().is_some_and(|id| waiting.contains(id));
                rows.retain(|row| row.kind != "due" || !is_waiting(row));
            }
            let mut problems: Vec<Queued> = sqlx::query_as(
                "SELECT id, task_id, project_id, '' AS content, kind, title, body, due, attempts FROM notify_queue
                 WHERE target_id = $1 AND kind IN ('sync', 'problem') AND next_at <= $2 AND created_at > $3
                 ORDER BY id DESC",
            )
            .bind(target_id)
            .bind(until)
            .bind(until - DAY_MS)
            .fetch_all(&mut *tx)
            .await?;
            // Access may have ended since.
            let projects: Vec<Queued> = sqlx::query_as(
                "SELECT q.id, q.task_id, q.project_id, '' AS content, q.kind, q.title,
                    COALESCE(m.own_name, p.name) AS body, q.due, q.attempts
                 FROM notify_queue q JOIN projects p ON p.id = q.project_id
                 JOIN project_members m ON m.project_id = p.id AND m.user_id = $1
                 WHERE q.target_id = $2 AND q.next_at <= $3 AND q.created_at > $4
                    AND (q.kind <> 'owner' OR p.owner_id = $1)
                 ORDER BY q.id",
            )
            .bind(&target.user_id)
            .bind(target_id)
            .bind(until)
            .bind(until - DAY_MS)
            .fetch_all(&mut *tx)
            .await?;
            rows.extend(projects);
            // Only the latest of each matters.
            let mut seen = HashSet::new();
            problems.retain(|row| seen.insert((row.kind.clone(), row.title.clone())));
            rows.extend(problems.into_iter().rev());
            rows.extend(read_overview(&mut tx, target, target_id, until, &now).await?);
            rows.retain(|row| wants(&target.settings, &row.kind));
        }
        let keep: HashSet<_> = rows.iter().map(|row| row.id.as_str()).collect();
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
        let stop = self.stop_link(&target.id).await?;
        let link = self.link(message);
        let details = match &message.task {
            Some(id) => self.details(target, id).await?,
            None if message.kind == "sync" => self.last_synced(&target.user_id).await?,
            None => vec![],
        };
        let mut list = self.items(target, &message.tasks).await?;
        if list.is_empty() && message.task.is_none() && message.kind != "sync" {
            // Gone in the meantime, or not about tasks.
            let lines = message.body.lines().filter(|_| message.body.contains('\n'));
            list.extend(lines.map(|line| mail::Item {
                name: line.to_owned(),
                about: String::new(),
                priority: 4,
                link: None,
            }));
        } else if message.more > 0 {
            list.push(mail::Item {
                name: format!("and {} more", message.more),
                about: String::new(),
                priority: 4,
                link: None,
            });
        }
        let stopped = tell_nothing_syncs(&message.body);
        // The task matters more than who assigned it.
        let assigned = message.kind == "assigned" && message.task.is_some();
        // Until that is done, for who uses it.
        let today = target.settings.now().format("%Y-%m-%d").to_string();
        let planned = target.settings.get("planned");
        let is_planned = planned.is_some_and(|planned| planned["date"] == *today);
        let can_plan = message.kind == "overview" && target.settings.has("plan") && !is_planned;
        let plan = format!("{}/plan", self.config.public_url);
        let letter = Letter {
            subject: &message.title,
            above: assigned.then_some(&*message.title),
            title: Some(if assigned {
                &message.body
            } else {
                &message.title
            }),
            // Without what is said elsewhere already.
            text: match message.due {
                _ if assigned || !list.is_empty() => "",
                _ if message.kind == "sync" => &stopped,
                Some(_) if !details.is_empty() => "",
                _ => &message.body,
            },
            list,
            details,
            button: Some(match message.task {
                Some(_) => ("Open task", &link),
                None if message.page.starts_with("/settings") => ("Open settings", &link),
                None if message.page == "/today" => ("Open Today", &link),
                None if message.page.starts_with("/project/") => ("Open project", &link),
                None => ("Open Wobbo", &link),
            }),
            other: can_plan.then_some(("Plan my day", &plan)),
            stop: Some(&stop),
            accent: Accent::of(&target.settings, &self.options().accent),
        };
        Ok(match self.mail.send_letter(&to, &letter).await {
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
        })
    }

    /// When their tasks were last the same as in the other app.
    pub async fn last_synced(&self, user_id: &str) -> Result<Vec<(&'static str, String)>> {
        let found: Option<(Option<i64>, String)> = sqlx::query_as(
            "SELECT s.synced_at, u.settings FROM account_syncs s JOIN users u ON u.id = s.user_id
             WHERE s.user_id = $1",
        )
        .bind(user_id)
        .fetch_optional(&self.db)
        .await?;
        Ok(match found {
            Some((Some(at), settings)) => {
                let settings = Settings::from(settings);
                let (at, now) = (clock(&settings, at), clock(&settings, now()));
                let day = describe_day(&at[..10], &now);
                let time = format_time(&at[11..], &settings);
                vec![("Last synced", format!("{day} at {time}"))]
            }
            _ => vec![],
        })
    }

    /// Tasks for a list, in this order. Only those that someone can see.
    async fn items(&self, target: &Target, ids: &[String]) -> Result<Vec<mail::Item>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        type Row = (
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            String,
            i64,
        );
        let places: Vec<_> = (2..ids.len() + 2).map(|n| format!("${n}")).collect();
        let sql = format!(
            "SELECT t.id, t.content, t.due_date, t.due_time, t.recurrence, COALESCE(m.own_name, p.name), t.priority
             FROM tasks t JOIN projects p ON p.id = t.project_id
             JOIN project_members m ON m.project_id = p.id AND m.user_id = $1
             WHERE t.id IN ({})",
            places.join(", ")
        );
        let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(&target.user_id);
        for id in ids {
            query = query.bind(id);
        }
        let mut rows: Vec<Row> = query.fetch_all(&self.db).await?;
        rows.sort_by_key(|row| ids.iter().position(|id| *id == row.0));
        let now = clock(&target.settings, now());
        let item = |(id, content, date, time, rule, project, priority): Row| {
            let mut about = vec![];
            if let Some(date) = date {
                let time = time.map(|time| format_time(&time, &target.settings));
                let flexible = rule.is_some_and(|rule| rule.contains("FLEX=1"));
                if *date < now[..10] && !flexible {
                    about.push("Overdue".to_owned());
                }
                about.extend(match (date == now[..10], time) {
                    (true, time) => time,
                    (false, None) => Some(describe_day(&date, &now)),
                    (false, Some(time)) => Some(format!("{} at {time}", describe_day(&date, &now))),
                });
            }
            about.push(project);
            mail::Item {
                name: shorten(&plain_name(&content), 200),
                about: about.join(" · "),
                priority,
                link: Some(format!("{}/today?task={id}", self.config.public_url)),
            }
        };
        Ok(rows.into_iter().map(item).collect())
    }

    /// What there is to know about a task, for someone who can see it.
    async fn details(&self, target: &Target, task_id: &str) -> Result<Vec<(&'static str, String)>> {
        type Row = (Option<String>, Option<String>, String, String, i64);
        let row: Option<Row> = sqlx::query_as(
            "SELECT t.due_date, t.due_time, t.description, COALESCE(m.own_name, p.name), t.priority
             FROM tasks t JOIN projects p ON p.id = t.project_id
             JOIN project_members m ON m.project_id = p.id AND m.user_id = $2
             WHERE t.id = $1",
        )
        .bind(task_id)
        .bind(&target.user_id)
        .fetch_optional(&self.db)
        .await?;
        let Some((date, time, notes, project, priority)) = row else {
            return Ok(vec![]);
        };
        let mut details = vec![];
        if let Some(date) = date {
            let mut when = describe_day(&date, &clock(&target.settings, now()));
            if let Some(time) = time {
                when += &format!(" at {}", format_time(&time, &target.settings));
            }
            details.push(("Date", when));
        }
        details.push(("Project", project));
        if let Some(name) = mail::priority_name(priority) {
            details.push(("Priority", name.to_owned()));
        }
        if !notes.trim().is_empty() {
            details.push(("Notes", shorten(notes.trim(), 500)));
        }
        Ok(details)
    }

    /// Where someone can turn off these emails without signing in.
    async fn stop_link(&self, target_id: &str) -> Result<String> {
        let mut conn = self.db.acquire().await?;
        // Those from before this existed have none yet.
        sqlx::query("UPDATE notify_targets SET secret = $1 WHERE id = $2 AND secret = ''")
            .bind(random_token())
            .bind(target_id)
            .execute(&mut *conn)
            .await?;
        let token: String = sqlx::query_scalar("SELECT secret FROM notify_targets WHERE id = $1")
            .bind(target_id)
            .fetch_one(&mut *conn)
            .await?;
        Ok(format!("{}/api/stop-mail/{token}", self.config.public_url))
    }

    /// Where a message leads to.
    fn link(&self, message: &Message) -> String {
        let site = &self.config.public_url;
        match &message.task {
            Some(id) => format!("{site}/today?task={id}"),
            None => format!("{site}{}", message.page),
        }
    }

    async fn send_push(&self, target: &Target, local: bool, message: &Message) -> Result<Outcome> {
        let (key, secret) = target.secret.split_once(' ').unwrap_or_default();
        let own = self.push_key().await?;
        let mut body = message.body.clone();
        let text = loop {
            let text = json!({
                "title": message.title,
                "body": body,
                "task": message.task,
                "due": message.due,
                "page": message.page,
                "tag": message.tag,
                // So that the app can offer to reply.
                "kind": message.kind,
            });
            let text = text.to_string();
            if text.len() <= push::MAX_TEXT || body.chars().count() <= 1 {
                break text;
            }
            // There is less room when letters take more than one byte.
            body = shorten(&body, body.chars().count() * 3 / 4);
        };
        let body = push::Receiver::new(key, secret)?.encrypt(&text)?;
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

pub async fn show(State(app): State<App>, user: User, headers: HeaderMap) -> Result<Json<Value>> {
    let key = push::public_text(&app.push_key().await?);
    let ntfy = find_ntfy(&mut *app.db.acquire().await?, &user.id).await?;
    // Whether it is on, and the problem.
    let email: Option<Option<String>> = sqlx::query_scalar(
        "SELECT problem FROM notify_targets WHERE user_id = $1 AND kind = 'email'",
    )
    .bind(&user.id)
    .fetch_optional(&app.db)
    .await?;
    let session = cookie(&headers, "session").map(|token| hash_token(&token));
    let here: Option<Option<String>> = sqlx::query_scalar(
        "SELECT problem FROM notify_targets WHERE session_hash = $1 AND kind = 'push'",
    )
    .bind(session)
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
        // Why the last one didn't arrive in this browser.
        "push_problem": here.flatten(),
        // Missing when the server can't send email.
        "email": (app.mail.enabled() && !user.is_without_mail(&app)).then(|| json!({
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

fn test_message() -> Message {
    Message {
        title: "It works".into(),
        body: "This is where your reminders will show up.".into(),
        task: None,
        due: None,
        tasks: vec![],
        more: 0,
        kind: "test".into(),
        page: "/".into(),
        tag: "test".into(),
        urgent: true,
    }
}

fn problem_of(outcome: Outcome) -> Option<String> {
    match outcome {
        Outcome::Delivered => None,
        Outcome::Refused(problem)
        | Outcome::Missing(problem)
        | Outcome::Failed(problem)
        | Outcome::Gone(problem) => Some(problem),
    }
}

/// Send something right away, and tell how that went.
pub async fn test_ntfy(State(app): State<App>, user: User) -> Result<Json<Value>> {
    require_on(&app)?;
    let ntfy = find_ntfy(&mut *app.db.acquire().await?, &user.id).await?;
    let (url, token, _) = ntfy.ok_or_else(Error::not_found)?;
    let message = test_message();
    let _permit = app.webhooks.reserve_test()?;
    let local = allows_local(&app, user.is_admin.0);
    let error = problem_of(app.send_ntfy(&url, &token, local, &message).await?);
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
    if user.is_without_mail(&app) {
        user.require_no_demo()?;
    }
    let mut tx = app.write().await?;
    sqlx::query(
        "INSERT INTO notify_targets (id, user_id, kind, url, secret, created_at)
         SELECT $1, $2, 'email', '', $4, $3 WHERE NOT EXISTS (
            SELECT 1 FROM notify_targets WHERE user_id = $2 AND kind = 'email')",
    )
    .bind(new_id())
    .bind(&user.id)
    .bind(now())
    .bind(random_token())
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The link in emails. This only asks, as programs that check emails for
/// viruses open links too.
pub async fn ask_to_stop_mail(
    State(app): State<App>,
    Path(token): Path<String>,
) -> Result<Html<String>> {
    let found: Option<String> = sqlx::query_scalar(
        "SELECT u.email FROM notify_targets n JOIN users u ON u.id = n.user_id
         WHERE n.kind = 'email' AND n.secret = $1 AND n.secret <> ''",
    )
    .bind(&token)
    .fetch_optional(&app.db)
    .await?;
    let name = app.options().name.clone();
    let accent = Accent::named(&app.options().accent);
    Ok(Html(match found {
        Some(email) => {
            let text = format!("{name} sends reminders to {email}.");
            mail::page(&accent, "Turn off these emails?", &text, Some("Turn off"))
        }
        None => mail::page(&accent, "These emails are off", STOPPED, None),
    }))
}

const STOPPED: &str = "You can turn them on again in the settings, under Reminders.";

/// Turn off emails, from the page above or by the mail program of someone.
pub async fn stop_mail(State(app): State<App>, Path(token): Path<String>) -> Result<Html<String>> {
    sqlx::query("DELETE FROM notify_targets WHERE kind = 'email' AND secret = $1 AND secret <> ''")
        .bind(&token)
        .execute(&app.db)
        .await?;
    let accent = Accent::named(&app.options().accent);
    Ok(Html(mail::page(
        &accent,
        "These emails are off",
        STOPPED,
        None,
    )))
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
    if user.is_demo() && !demo_accounts::is_push_service(&url) {
        return Err(Error::bad(
            "A demo account can only send notifications to a browser",
        ));
    }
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

/// The same as for ntfy, for this browser.
pub async fn test_push(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
) -> Result<Json<Value>> {
    require_on(&app)?;
    let session = cookie(&headers, "session").map(|token| hash_token(&token));
    let target: Target = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_TARGET} AND n.kind = 'push' AND n.session_hash = $2"
    )))
    .bind(now())
    .bind(session)
    .fetch_optional(&app.db)
    .await?
    .ok_or_else(Error::not_found)?;
    let _permit = app.webhooks.reserve_test()?;
    let local = allows_local(&app, user.is_admin.0);
    let error = problem_of(app.send_push(&target, local, &test_message()).await?);
    set_problem(&mut *app.db.acquire().await?, &target.id, error.as_deref()).await?;
    Ok(Json(json!({ "error": error })))
}

#[derive(Deserialize)]
pub struct LaterInput {
    task_id: String,
}

/// Remind of a task again in an hour. That doesn't change the task, which
/// others may see too, and which may repeat at this time.
pub async fn remind_later(
    State(app): State<App>,
    user: User,
    Json(input): Json<LaterInput>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let task = tasks::find(&mut tx, &user.id, &input.task_id).await?;
    let (Some(date), Some(time), None) = (&task.due_date, &task.due_time, task.completed_at) else {
        return Err(Error::bad("There is nothing to be reminded of anymore"));
    };
    // Also when this is asked for on several devices.
    sqlx::query(
        "DELETE FROM notify_queue WHERE kind = 'due' AND task_id = $1
            AND target_id IN (SELECT id FROM notify_targets WHERE user_id = $2)",
    )
    .bind(&task.id)
    .bind(&user.id)
    .execute(&mut *tx)
    .await?;
    let due = format!("{date}T{time}");
    let entry = reminder(&user.id, &task.id, &due, Some(now() + LATER_MS));
    add(&mut tx, entry).await?;
    tx.commit().await?;
    app.notifications.wake();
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
    fn takes_markdown_out() {
        for (text, expected) in [
            ("I called **two** of *them*", "I called two of them"),
            ("# Title\n> quoted _so_\n#tag", "Title\nquoted so\n#tag"),
            (
                "See [the **site**](https://a.example/b_c).",
                "See the site.",
            ),
            (
                "2 * 3 * 4, snake_case_name and 5*6*7",
                "2 * 3 * 4, snake_case_name and 5*6*7",
            ),
            ("~~old~~ `a *b* c` ***both***", "old a *b* c both"),
            ("```sh\nls\n```\n- [ ] milk", "ls\n- [ ] milk"),
            (
                "**not closed, [x](javascript:1)",
                "**not closed, [x](javascript:1)",
            ),
            (r"\*so\* C:\new \", r"*so* C:\new \"),
            (
                "foo**bar** my__init__file a*b*",
                "foobar my__init__file a*b*",
            ),
            ("", ""),
        ] {
            assert_eq!(plain(text), expected);
        }
        plain(&"*a ".repeat(2_600));
        plain(&"[".repeat(7_999));
    }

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
                    project_id: None,
                    id: format!("{i}"),
                    task_id: Some(format!("task {i}")),
                    content: format!("Task {i}"),
                    kind: "due".into(),
                    title: format!("Task {i}"),
                    body: "9:00".into(),
                    due: Some("2026-03-01T09:00".into()),
                    attempts: 0,
                    tasks: vec![],
                    more: 0,
                })
                .collect()
        };
        let now = "2026-03-01T09:00";
        assert_eq!(compose(rows(5), now).len(), 5);
        let one = compose(rows(12), now);
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].0.title, "12 tasks are due");
        assert!(one[0].0.body.ends_with("Task 9\nand 2 more"));
        assert_eq!(one[0].1.len(), 12);
        let early = compose(rows(6), "2026-03-01T08:50");
        assert_eq!(early[0].0.title, "6 tasks are due soon");
    }

    #[test]
    fn looks_ahead_when_the_clocks_change() {
        let settings = Settings::from(r#"{"timezone":"Europe/Amsterdam"}"#.to_owned());
        let at = |text: &str| {
            DateTime::parse_from_rfc3339(text)
                .unwrap()
                .timestamp_millis()
        };
        // They go from 2:00 to 3:00 that night.
        let night = at("2026-03-29T01:30:00+01:00");
        assert_eq!(clock(&settings, night), "2026-03-29T01:30");
        assert_eq!(clock_after(&settings, night, 60), "2026-03-29T03:30");
        let day = at("2026-03-28T09:00:00+01:00");
        assert_eq!(clock_after(&settings, day, 24 * 60), "2026-03-29T09:00");
    }

    #[test]
    fn says_when_it_is_due() {
        let settings = Settings::from(r#"{"time_format":"12"}"#.to_owned());
        let describe = |due: &str| describe_due(due, "2026-12-31T08:00", &settings);
        assert_eq!(describe("2026-12-31T21:05"), "9:05 PM");
        assert_eq!(describe("2027-01-01T09:00"), "Tomorrow at 9:00 AM");
        assert_eq!(describe("2027-01-04T09:00"), "Monday 4 January at 9:00 AM");
    }
}
