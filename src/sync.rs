//! Keeps projects up to date with an account at another app, through its API. The
//! user gives us a key for that. This is about what changes there, see `there` for
//! the other way.
//!
//! The other app tells what changed since the last time. For each task we remember
//! how it was there, so what someone changed here stays unless the same thing
//! changed there. Tasks from an import are recognized, see `import.rs`.
//!
//! Asking is cheap when nothing changed. It happens often while the user has the app
//! open, and less and less when nothing happens, to work with many users.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    path::{Path as FilePath, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use aes_gcm::{
    Aes256Gcm,
    aead::{Aead, KeyInit},
};
use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::IntoResponse,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    sync::{Notify, Semaphore},
    task::JoinSet,
};

use crate::{
    App,
    audit::{self, Area},
    auth::{Settings, User, clean_text},
    changes,
    db::{Conn, DAY_MS, Flag, client_id, happened_ever, id_taken, new_id, now},
    delivery,
    error::{Error, Result},
    import, notices, notify, projects,
    recurrence::Rule,
    reimport::{Here, There},
    tasks::{self, Task, TaskInput, clean_label},
};

pub mod format;
mod peer;
pub mod people;
mod remote;
pub mod server;
pub mod there;
mod todoist;
pub mod twice;

use format::{Answer, Extra, Of, TaskChange};
use peer::Peer;
pub use peer::{EXPORT, HELLO, PATH};
use people::{linked_people, save_member, save_person};
use remote::Remote;
use there::{Ours, Sent};
pub use todoist::API;

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ANSWER: usize = 64 * 1024 * 1024;
/// Accounts to ask about at the same time.
const AT_ONCE: usize = 100;
/// Larger answers than this are only handled a few at a time, for the memory.
const LARGE: usize = 2 * 1024 * 1024;
/// How long a server can take before another one tries.
const BUSY_MS: i64 = 5 * 60_000;
/// How often to ask while the user has the app open.
const OFTEN_MS: i64 = 10_000;
/// How often otherwise, at first and when nothing changes for long.
const SELDOM_MS: i64 = 60_000;
const RARELY_MS: i64 = 30 * 60_000;
const RETRY_MS: i64 = 30_000;
const MAX_RETRY_MS: i64 = 30 * 60_000;
/// Tell the user after failing this many times, which is after about an hour.
const TELL_AFTER: i64 = 7;
const KEEP_LOG: i64 = 100;
/// Tasks to handle before others can change something, and how long to let them.
const STEP: usize = 250;
const BETWEEN: Duration = Duration::from_millis(60);
/// How long to wait for others that finish at about the same time.
const GATHER: Duration = Duration::from_millis(100);

#[derive(Clone)]
pub struct Syncs {
    wake: Arc<Notify>,
    client: reqwest::Client,
    large: Arc<Semaphore>,
    /// Who has the app open, and how many times.
    open: Arc<Mutex<HashMap<String, usize>>>,
    /// Those without changes, and where to go on. They are stored together, as each
    /// time that something is stored takes long compared to the rest.
    unchanged: Arc<Mutex<Vec<(Sync, String)>>>,
}

impl Default for Syncs {
    fn default() -> Self {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Wobbo")
            .build()
            .expect("the HTTP client has valid settings");
        Self {
            wake: Default::default(),
            client,
            large: Arc::new(Semaphore::new(2)),
            open: Default::default(),
            unchanged: Default::default(),
        }
    }
}

/// How many people to tell at once that syncing is turned off.
const TELL_AT_ONCE: i64 = 50;

/// Counts someone as having the app open for as long as this exists.
pub struct Open(Syncs, String);

impl Drop for Open {
    fn drop(&mut self) {
        let mut open = self.0.open.lock().unwrap();
        if let Some(count) = open.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                open.remove(&self.1);
            }
        }
    }
}

impl App {
    pub fn wake_syncs(&self) {
        self.syncs.wake.notify_one();
    }

    /// Someone opened the app, so what they see should be up to date soon.
    pub fn opened(&self, user_id: &str) -> Open {
        let mut open = self.syncs.open.lock().unwrap();
        *open.entry(user_id.to_owned()).or_default() += 1;
        drop(open);
        let (app, user_id) = (self.clone(), user_id.to_owned());
        let guard = Open(self.syncs.clone(), user_id.clone());
        tokio::spawn(async move {
            if let Err(error) = app.sync_soon(&user_id).await {
                tracing::warn!("failed to plan a sync: {error:?}");
            }
        });
        guard
    }

    async fn sync_soon(&self, user_id: &str) -> Result<()> {
        // Most have none, and only reading doesn't keep others waiting.
        let next: Option<i64> = sqlx::query_scalar(
            "SELECT next_at FROM account_syncs WHERE user_id = $1 AND state = 'on' AND failures = 0",
        )
        .bind(user_id)
        .fetch_optional(&self.db)
        .await?;
        if next.is_some_and(|next| next > now() + OFTEN_MS) {
            sqlx::query("UPDATE account_syncs SET next_at = $1 WHERE user_id = $2")
                .bind(now())
                .bind(user_id)
                .execute(&self.db)
                .await?;
            self.syncs.wake.notify_one();
        }
        Ok(())
    }
}

// The key of the other app. It gives access to everything there, so a copy of the
// database alone must not be enough to use it.

/// Where the secret is that goes with an SQLite database.
pub fn secret_file(database_url: &str) -> Option<PathBuf> {
    let path = database_url.strip_prefix("sqlite:")?.split('?').next()?;
    let path = path.trim_start_matches("//");
    if path.is_empty() || path.starts_with(":memory:") {
        return None;
    }
    let mut name = FilePath::new(path).as_os_str().to_owned();
    name.push(".key");
    Some(name.into())
}

/// Where the secret comes from, for administrators.
pub fn secret_key(config: &crate::config::Config) -> &'static str {
    match (&config.secret_key, secret_file(&config.database_url)) {
        (Some(_), _) => "set",
        (None, Some(_)) => "file",
        (None, None) => "missing",
    }
}

fn cipher(app: &App) -> Result<Aes256Gcm> {
    /// Only make it once.
    static MAKING: Mutex<()> = Mutex::new(());
    let _making = MAKING.lock().unwrap();
    let secret = match (
        &app.config.secret_key,
        secret_file(&app.config.database_url),
    ) {
        (Some(secret), _) => secret.clone().into_bytes(),
        (None, Some(file)) => {
            if !file.exists() {
                let mut secret = [0; 32];
                getrandom::fill(&mut secret).expect("system randomness is available");
                crate::transfer::create(&file)?;
                std::fs::write(&file, BASE64_STANDARD.encode(secret))
                    .map_err(anyhow::Error::from)?;
            }
            std::fs::read(&file).map_err(anyhow::Error::from)?
        }
        (None, None) => {
            return Err(Error::bad(
                "An administrator has to set WOBBO_SECRET_KEY on the server first",
            ));
        }
    };
    let key = Sha256::digest([b"account sync ", secret.as_slice()].concat());
    Ok(Aes256Gcm::new_from_slice(&key).expect("the size is right"))
}

/// It only works for the account that it was meant for.
fn encrypt(app: &App, user_id: &str, token: &str) -> Result<String> {
    let mut nonce = [0; 12];
    getrandom::fill(&mut nonce).expect("system randomness is available");
    let text = format!("{user_id} {token}");
    let sealed = cipher(app)?
        .encrypt(&nonce.into(), text.as_bytes())
        .map_err(|_| anyhow::anyhow!("failed to encrypt"))?;
    Ok(BASE64_STANDARD.encode([nonce.as_slice(), &sealed].concat()))
}

fn decrypt(app: &App, user_id: &str, sealed: &str) -> Result<Option<String>> {
    let bytes = BASE64_STANDARD.decode(sealed).unwrap_or_default();
    let Some((nonce, sealed)) = bytes.split_first_chunk::<12>() else {
        return Ok(None);
    };
    let text = cipher(app)?.decrypt(&(*nonce).into(), sealed).ok();
    let text = text.and_then(|text| String::from_utf8(text).ok());
    Ok(text.and_then(|text| Some(text.strip_prefix(user_id)?.strip_prefix(' ')?.to_owned())))
}

enum Failure {
    /// The key doesn't work, only the user can fix that.
    Refused,
    /// It can't go on, and only the user can do something about that.
    Stopped(String),
    /// Asked too much, wait for this many seconds.
    Wait(i64),
    /// Worth trying again.
    Temporary(String),
}

impl Failure {
    fn message(&self) -> String {
        match self {
            Self::Refused => "The key isn't accepted anymore. Enter a new one".into(),
            Self::Wait(_) => "The other app wants us to wait a moment".into(),
            Self::Stopped(message) | Self::Temporary(message) => message.clone(),
        }
    }
}

fn clean_description(text: &str) -> String {
    let text = text.trim().chars().filter(|c| *c != '\0');
    let text: String = text.take(20_000).collect();
    text.trim().to_owned()
}

/// Without spaces around it and not too long. None when nothing is left.
fn shorten(text: &str, max: usize) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text: String = text.chars().filter(|c| !c.is_control()).take(max).collect();
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Those that aren't possible here are left out.
fn clean_labels(labels: &[String]) -> BTreeSet<String> {
    let labels = labels.iter().filter_map(|label| clean_label(label).ok());
    labels.take(100).collect()
}

/// A task as it is there. The IDs are those there.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Base {
    name: String,
    description: String,
    priority: i64,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<String>,
    labels: BTreeSet<String>,
    project: String,
    section: Option<String>,
    parent: Option<String>,
    assignee: Option<String>,
    done: bool,
    last_done_at: Option<i64>,
    /// What the translator remembers.
    extra: Extra,
    /// It was deleted there and stayed here, so it isn't sent again.
    gone: bool,
    /// We just sent the date, which can be written differently there.
    echo: bool,
}

impl Base {
    /// What isn't mentioned stays as it was before.
    fn read(change: &TaskChange, before: Option<&Self>) -> Self {
        let set = change.set.clone();
        let mut read = before.cloned().unwrap_or(Self {
            name: "Task without a name".into(),
            priority: 4,
            ..Self::default()
        });
        (read.gone, read.echo) = (false, false);
        if let (None, Some((description, extra))) = (before, &change.if_new) {
            read.description = clean_description(description);
            read.extra = extra.clone();
        }
        // Nobody wants to lose a name.
        if let Some(name) = set.name.and_then(|name| shorten(&name, tasks::MAX_CONTENT)) {
            read.name = name;
        }
        if let Some(description) = set.description {
            read.description = clean_description(&description);
        }
        if let Some(priority) = set.priority {
            read.priority = priority.clamp(1, 4);
        }
        if let Some(date) = set.date {
            read.due_date = date.filter(|date| tasks::parse_date(date).is_ok());
        }
        if let Some(time) = set.time {
            read.due_time = time.filter(|time| tasks::check_time(time).is_ok());
        }
        if let Some(rule) = set.repeat {
            read.recurrence = rule.filter(|rule| Rule::parse(rule).is_some());
        }
        if read.due_date.is_none() {
            (read.due_time, read.recurrence) = (None, None);
        }
        if let Some(labels) = set.labels {
            read.labels = clean_labels(&labels);
        }
        if let Some(project) = set.project {
            read.project = project.unwrap_or_default();
        }
        if let Some(section) = set.section {
            read.section = section;
        }
        if let Some(parent) = set.parent {
            read.parent = parent;
        }
        if let Some(assignee) = set.assignee {
            read.assignee = assignee;
        }
        if let Some(done) = set.done {
            read.done = done;
        }
        if let Some(at) = set.last_done_at {
            read.last_done_at = Some(at);
        }
        read.extra.extend(change.extra.clone());
        read
    }

    /// What to change about a task here, for what changed there. The place isn't
    /// part of this.
    fn changes_since(&self, before: &Self, task: &Task) -> TaskInput {
        let mut input = TaskInput::default();
        if self.name != before.name {
            input.content = Some(self.name.clone());
        }
        if self.description != before.description {
            input.description = Some(self.description.clone());
        }
        if self.priority != before.priority {
            input.priority = Some(self.priority);
        }
        let schedule = |base: &Self| {
            let Self {
                due_date,
                due_time,
                recurrence,
                ..
            } = base.clone();
            (due_date, due_time, recurrence)
        };
        if schedule(self) != schedule(before) {
            let (date, time, recurrence) = schedule(self);
            input.due_date = Some(date);
            input.due_time = Some(time);
            // Someone can have a rule here that the other app doesn't know.
            if self.recurrence != before.recurrence {
                input.recurrence = Some(recurrence);
            }
        }
        if self.labels != before.labels {
            let stays =
                |label: &&String| self.labels.contains(*label) || !before.labels.contains(*label);
            let labels: BTreeSet<_> = task
                .labels
                .iter()
                .filter(stays)
                .chain(&self.labels)
                .collect();
            input.labels = Some(labels.into_iter().take(100).cloned().collect());
        }
        input
    }

    fn has_moved(&self, before: &Self) -> bool {
        // The section of a subtask is that of its parent.
        let section = |base: &Self| base.section.clone().filter(|_| base.parent.is_none());
        self.project != before.project
            || self.parent != before.parent
            || section(self) != section(before)
    }
}

// Making the same changes here.

#[derive(Clone, sqlx::FromRow)]
struct Sync {
    id: String,
    user_id: String,
    token: String,
    /// Another Wobbo server, or nothing for the other app.
    address: Option<String>,
    /// The ID of that server.
    server: Option<String>,
    account_id: String,
    account_name: String,
    cursor: Option<String>,
    #[sqlx(try_from = "i64")]
    reload: Flag,
    #[sqlx(try_from = "i64")]
    new_projects: Flag,
    #[sqlx(try_from = "i64")]
    deletes: Flag,
    direction: String,
    #[sqlx(try_from = "i64")]
    deletes_there: Flag,
    new_there: i64,
    sending: Option<String>,
    sent: Option<String>,
    toll: Option<String>,
    toll_since: i64,
    asked: Option<String>,
    confirmed: Option<String>,
    version: i64,
    state: String,
    problem: Option<String>,
    failures: i64,
    quiet: i64,
    synced_at: Option<i64>,
    next_at: i64,
}

impl Sync {
    /// Whether changes there come here.
    fn is_here(&self) -> bool {
        self.direction != "there"
    }

    /// Whether changes here go there.
    fn is_there(&self) -> bool {
        self.direction != "here"
    }
}

#[derive(Default)]
struct Counts {
    added: usize,
    updated: usize,
    completed: usize,
    deleted: usize,
    /// What else happened.
    remarks: Vec<String>,
}

impl Counts {
    fn describe(&self) -> Option<String> {
        let parts = [
            (self.added, "added"),
            (self.updated, "changed"),
            (self.completed, "completed"),
            (self.deleted, "deleted"),
        ];
        let parts: Vec<_> = parts
            .iter()
            .filter(|(count, _)| *count > 0)
            .map(|(count, what)| format!("{count} {what}"))
            .collect();
        let mut lines = vec![];
        if !parts.is_empty() {
            lines.push(format!("Tasks: {}", parts.join(", ")));
        }
        lines.extend(self.remarks.iter().take(20).cloned());
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// How much something takes away here. People do that too, but so could a mistake
/// there, or in this code.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Toll {
    /// Only for what goes there.
    added: usize,
    deleted: usize,
    completed: usize,
    /// With another name, or without the description or labels they had.
    overwritten: usize,
}

impl Toll {
    fn read(text: Option<&str>) -> Option<Self> {
        serde_json::from_str(text?).ok()
    }

    fn plus(&self, other: &Self) -> Self {
        Self {
            added: self.added + other.added,
            deleted: self.deleted + other.deleted,
            completed: self.completed + other.completed,
            overwritten: self.overwritten + other.overwritten,
        }
    }

    fn within(&self, other: &Self) -> bool {
        self.added <= other.added
            && self.deleted <= other.deleted
            && self.completed <= other.completed
            && self.overwritten <= other.overwritten
    }

    /// Whether this is too much for one day without asking, of this many tasks.
    fn is_too_much(&self, all: usize) -> bool {
        let over = |count: usize, few: usize, most: usize| {
            count > most || (count >= few && count * 2 > all)
        };
        self.added > 300
            || over(self.deleted, 3, (all / 10).clamp(10, 50))
            || over(self.completed, 10, (all / 4).clamp(30, 100))
            || over(self.overwritten, 10, (all / 4).clamp(30, 100))
    }

    fn describe(&self, names: &[String], from: &str, to: &str) -> String {
        let parts = [
            (self.added, "add"),
            (self.deleted, "delete"),
            (self.completed, "complete"),
            (self.overwritten, "overwrite"),
        ];
        let parts: Vec<_> = (parts.iter().filter(|(count, _)| *count > 0))
            .map(|(count, what)| match count {
                1 => format!("{what} 1 task"),
                _ => format!("{what} {count} tasks"),
            })
            .collect();
        let such = match names {
            [] => String::new(),
            _ => format!(", such as {}", names.join(", ")),
        };
        let parts = parts.join(" and ");
        format!("Changes {from} would {parts} {to}{such}. That didn’t happen yet. Is it right?")
    }
}

struct Apply<'a> {
    app: &'a App,
    sync: &'a Sync,
    settings: Settings,
    /// The projects here by their ID there. Those without aren't included.
    places: HashMap<String, Option<String>>,
    sections: HashMap<String, Option<String>>,
    /// What sections are called there.
    names: HashMap<String, String>,
    /// Who people there are here.
    people: HashMap<String, String>,
    /// To take over changes to what was imported before.
    here: HashMap<String, Here>,
    counts: Counts,
    changed: BTreeSet<String>,
    /// What the user allowed, or what is little enough. It can't become more.
    toll: Toll,
    deleted: HashSet<String>,
    completed: HashSet<String>,
}

type Known = HashMap<String, (String, Base)>;

impl Apply<'_> {
    /// Everything but the tasks. Tells how they were the last time, or what to ask
    /// the user first.
    async fn prepare(
        &mut self,
        conn: &mut Conn,
        answer: &mut Answer,
    ) -> Result<Result<Known, (Toll, String)>> {
        // First, as it tells who shares a project.
        self.remember_people(conn, answer).await?;
        let projects = std::mem::take(&mut answer.projects);
        self.projects(conn, projects, answer.all_projects).await?;
        self.sections(conn, std::mem::take(&mut answer.sections))
            .await?;
        self.people = linked_people(conn, self.sync).await?;
        let known = self.known(conn, &answer.tasks).await?;
        Ok(match self.check(conn, &answer.tasks, &known).await? {
            Some(question) => Err(question),
            None => Ok(known),
        })
    }

    /// What to ask the user first, if these take away much.
    async fn check(
        &mut self,
        conn: &mut Conn,
        items: &[TaskChange],
        known: &Known,
    ) -> Result<Option<(Toll, String)>> {
        if !self.sync.is_here() {
            return Ok(None);
        }
        let (toll, names) = self.count(conn, items, known).await?;
        self.toll = toll;
        if self.toll == Toll::default() {
            return Ok(None);
        }
        let confirmed = Toll::read(self.sync.confirmed.as_deref());
        if confirmed.is_some_and(|confirmed| self.toll.within(&confirmed)) {
            return Ok(None);
        }
        let open: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM sync_tasks s JOIN tasks t ON t.id = s.task_id
             WHERE s.sync_id = $1 AND t.completed_at IS NULL",
        )
        .bind(&self.sync.id)
        .fetch_one(conn)
        .await?;
        // Otherwise everything could go bit by bit.
        let before = self.toll_before();
        let today = before.plus(&self.toll);
        let all = open as usize + before.deleted + before.completed;
        if today.is_too_much(all) {
            let text = self.toll.describe(&names, "there", "here");
            return Ok(Some((self.toll.clone(), text)));
        }
        Ok(None)
    }

    /// What happened already on the same day.
    fn toll_before(&self) -> Toll {
        let recent = self.sync.toll_since > now() - DAY_MS;
        let before = Toll::read(self.sync.toll.as_deref()).filter(|_| recent);
        before.unwrap_or_default()
    }

    /// How much these take away here, without doing it. Also gives some names.
    async fn count(
        &self,
        conn: &mut Conn,
        items: &[TaskChange],
        known: &Known,
    ) -> Result<(Toll, Vec<String>)> {
        let mut names = vec![];
        let (mut deleted, mut completed) = (HashSet::new(), HashSet::new());
        let mut overwritten = 0;
        for item in items {
            let Some((id, base)) = known.get(&item.id) else {
                continue;
            };
            let takes = if item.deleted {
                if !self.sync.deletes.0 || !self.is_included(&base.project) {
                    continue;
                }
                let Ok(task) = tasks::find(conn, &self.sync.user_id, id).await else {
                    continue;
                };
                if self.reason_to_keep(conn, &task).await?.is_some() {
                    continue;
                }
                deleted.extend(open_below(conn, id).await?);
                true
            } else {
                let there = Base::read(item, Some(base));
                if !self.is_included(&there.project) {
                    continue;
                }
                let finishes = there.done && !base.done;
                if finishes {
                    completed.extend(open_below(conn, id).await?);
                }
                let lost = there.name != base.name
                    || (there.description.is_empty() && !base.description.is_empty())
                    || (there.labels.is_empty() && !base.labels.is_empty());
                overwritten += usize::from(lost);
                finishes || lost
            };
            if takes && names.len() < 3 {
                let name = shorten(&base.name, 40).unwrap_or_default();
                names.push(format!("“{name}”"));
            }
        }
        let toll = Toll {
            added: 0,
            deleted: deleted.len(),
            completed: completed.len(),
            overwritten,
        };
        Ok((toll, names))
    }

    /// The limits of this server.
    async fn check_room(&self, conn: &mut Conn) -> Result<()> {
        for project_id in &self.changed {
            self.app.require_room(conn, project_id, 0).await?;
        }
        Ok(())
    }

    async fn projects(
        &mut self,
        conn: &mut Conn,
        mut found: Vec<Of<format::Project>>,
        are_all: bool,
    ) -> Result<()> {
        type Row = (String, i64, i64, Option<String>, String);
        let rows: Vec<Row> = sqlx::query_as(
            "SELECT remote_id, included, made, project_id, name FROM sync_projects
             WHERE sync_id = $1",
        )
        .bind(&self.sync.id)
        .fetch_all(&mut *conn)
        .await?;
        let rows: HashMap<_, _> = rows.into_iter().map(|row| (row.0.clone(), row)).collect();
        for (remote_id, included, _, project_id, _) in rows.values() {
            let mut project_id = project_id.clone().filter(|_| *included != 0);
            // They can have left it since.
            if let Some(id) = &project_id
                && projects::require_member(conn, &self.sync.user_id, id)
                    .await
                    .is_err()
            {
                project_id = None;
            }
            self.places.insert(remote_id.clone(), project_id);
        }
        if are_all {
            let ids: HashSet<String> = found.iter().map(|project| project.id.clone()).collect();
            for (id, included, made, _, name) in rows.values() {
                if *included != 0 && *made != 0 && !id.starts_with("new:") && !ids.contains(id) {
                    found.push(Of {
                        id: id.clone(),
                        deleted: true,
                        set: format::Project {
                            name: Some(name.clone()),
                            ..format::Project::default()
                        },
                    });
                }
            }
        }
        found.sort_by_key(|project| project.set.position.unwrap_or(0));
        let me = server::server_id(conn).await?;
        for project in found {
            let row = rows.get(&project.id);
            let name = project.name();
            if project.is_gone() {
                if row.is_some_and(|row| row.1 != 0 && row.3.is_some()) {
                    let what = "isn’t there anymore, or archived. It stays here";
                    self.counts.remarks.push(format!("“{name}” {what}"));
                    sqlx::query(
                        "UPDATE sync_projects SET included = 0 WHERE sync_id = $1 AND remote_id = $2",
                    )
                    .bind(&self.sync.id)
                    .bind(&project.id)
                    .execute(&mut *conn)
                    .await?;
                }
                self.places.insert(project.id, None);
                continue;
            }
            let mut included = row.map_or(self.sync.new_projects.0, |row| row.1 != 0);
            let made = row.is_some_and(|row| row.2 != 0);
            let follows = project.set.follows.clone().unwrap_or_default();
            if included && !follows.is_empty() {
                let place = match self.places.get(&project.id).cloned().flatten() {
                    Some(id) => Some(id),
                    None => self.sync.place_of(conn, &project.id).await?,
                };
                let mut ours = match place {
                    Some(id) => server::follows(conn, &id, self.sync.server.as_deref()).await?,
                    None => BTreeSet::new(),
                };
                ours.insert(me.clone());
                if follows.iter().any(|id| ours.contains(id)) {
                    included = false;
                    self.places.insert(project.id.clone(), None);
                    let what = "is already synced another way, so not here as well";
                    self.counts.remarks.push(format!("“{name}” {what}"));
                }
            }
            if included && !made && !self.sync.is_here() {
                // Only what is here already goes there.
                let key = format!("csv:{}", project.id);
                let place = self.sync.place_of(conn, &project.id).await?;
                included = place.is_some();
                if let Some(id) = &place {
                    remember_import(conn, &self.sync.user_id, &key, id).await?;
                }
                self.places.insert(project.id.clone(), place);
            } else if included && !made {
                self.share(conn, &project, &name).await?;
                let id = self.make_project(conn, &project, &name).await?;
                self.changed.insert(id.clone());
                self.places.insert(project.id.clone(), Some(id));
            } else if let (Some(row), Some(Some(id))) = (row, self.places.get(&project.id))
                && row.4 != name
                && self.sync.is_here()
                && project.set.inbox != Some(true)
                // As anywhere else, others can't rename it.
                && (projects::require_owner(conn, &self.sync.user_id, id).await).is_ok()
            {
                sqlx::query("UPDATE projects SET name = $1 WHERE id = $2")
                    .bind(&name)
                    .bind(id)
                    .execute(&mut *conn)
                    .await?;
                self.changed.insert(id.clone());
            }
            let place = self.places.get(&project.id).cloned().flatten();
            sqlx::query(
                "INSERT INTO sync_projects (sync_id, remote_id, included, made, project_id, name,
                    follows)
                 VALUES ($1, $2, $3, $3, $4, $5, $6)
                 ON CONFLICT (sync_id, remote_id) DO UPDATE SET name = $5, included = $3, follows = $6, made = CASE
                    WHEN sync_projects.made = 1 THEN 1 ELSE $3 END,
                    project_id = COALESCE($4, sync_projects.project_id)",
            )
            .bind(&self.sync.id)
            .bind(&project.id)
            .bind(i64::from(included))
            .bind(place)
            .bind(&name)
            .bind((!follows.is_empty()).then(|| json!(follows).to_string()))
            .execute(&mut *conn)
            .await?;
        }
        Ok(())
    }

    /// Who else has this project there and here shares it, so nobody gets it twice.
    async fn share(
        &mut self,
        conn: &mut Conn,
        project: &Of<format::Project>,
        name: &str,
    ) -> Result<()> {
        let sync = self.sync;
        if sync.address.is_some() || project.set.inbox == Some(true) {
            return Ok(());
        }
        let (id, nobody) = (&project.id, HashSet::new());
        let others = twice::of_others(conn, &sync.user_id, &sync.account_id, id, &nobody);
        let Some(shared) = others.await? else {
            return Ok(());
        };
        let has_own = self.sync.place_of(conn, &project.id).await?.is_some();
        if !shared.is_same() {
            twice::ask_to_share(conn, &shared, &sync.user_id).await?;
            self.changed.insert(shared.project_id.clone());
            let what = "has this here too. Once they share it with you, you can use one together";
            let remark = format!("“{name}”: {} {what}", shared.owner);
            self.counts.remarks.push(remark);
        } else if !has_own {
            twice::join(conn, &shared.project_id, &sync.user_id).await?;
            remember_import(
                conn,
                &sync.user_id,
                &format!("csv:{}", project.id),
                &shared.project_id,
            )
            .await?;
            let remark = format!("“{name}” is shared with {} here too", shared.owner);
            self.counts.remarks.push(remark);
        }
        Ok(())
    }

    /// The project for one there, which is where it was imported if it was.
    async fn make_project(
        &self,
        conn: &mut Conn,
        project: &Of<format::Project>,
        name: &str,
    ) -> Result<String> {
        let user_id = &self.sync.user_id;
        let key = format!("csv:{}", project.id);
        let id = if let Some(id) = self.sync.place_of(conn, &project.id).await? {
            id
        } else if project.set.inbox == Some(true) {
            projects::inbox_id(conn, user_id).await?
        } else {
            self.app.require_room_for_project(conn, user_id).await?;
            let layout = match project.set.layout.as_deref() {
                Some("board") => "board",
                _ => "list",
            };
            let (id, color) = (
                self.free_id(conn, "projects", &project.id).await?,
                project.color(),
            );
            projects::insert(conn, id.clone(), user_id, name, color, layout, false).await?;
            id
        };
        remember_import(conn, user_id, &key, &id).await?;
        Ok(id)
    }

    /// An ID for something new. Between Wobbo servers it's the same on both, which is
    /// how it's recognized when it comes back through another one.
    async fn free_id(&self, conn: &mut Conn, table: &'static str, id: &str) -> Result<String> {
        if self.sync.address.is_some()
            && let Ok(id) = client_id(Some(id.to_owned()))
            && !id_taken(conn, table, &id).await?
        {
            return Ok(id);
        }
        Ok(new_id())
    }

    /// Remember who is there.
    async fn remember_people(&self, conn: &mut Conn, answer: &mut Answer) -> Result<()> {
        for person in std::mem::take(&mut answer.people) {
            let name = shorten(person.set.name.as_deref().unwrap_or_default(), 100);
            let email = shorten(person.set.email.as_deref().unwrap_or_default(), 200);
            save_person(conn, &self.sync.id, &person.id, name, email).await?;
        }
        for member in std::mem::take(&mut answer.members) {
            let (Some(project), Some(person)) = (member.set.project, member.set.person) else {
                continue;
            };
            save_member(conn, &self.sync.id, &project, &person, member.deleted).await?;
        }
        Ok(())
    }

    /// Who should do it here, if that changed there.
    async fn assign(
        &self,
        conn: &mut Conn,
        there: &Base,
        before: &Base,
        task: &Task,
        input: &mut TaskInput,
    ) -> Result<()> {
        if there.assignee == before.assignee {
            return Ok(());
        }
        let user = |base: &Base| self.people.get(base.assignee.as_ref()?).cloned();
        let project_id = input.project_id.as_ref().unwrap_or(&task.project_id);
        if let Some(user_id) = user(there) {
            // Otherwise the person has to join first.
            let is_member = projects::require_member(conn, &user_id, project_id).await;
            if is_member.is_ok() {
                input.assignee_id = Some(Some(user_id));
            }
        } else if user(before).is_some() && task.assignee_id == user(before) {
            input.assignee_id = Some(None);
        }
        Ok(())
    }

    async fn sections(
        &mut self,
        conn: &mut Conn,
        mut found: Vec<Of<format::Section>>,
    ) -> Result<()> {
        let rows: Vec<(String, Option<String>, String)> = sqlx::query_as(
            "SELECT remote_id, section_id, name FROM sync_sections WHERE sync_id = $1",
        )
        .bind(&self.sync.id)
        .fetch_all(&mut *conn)
        .await?;
        for (remote_id, section_id, name) in rows {
            self.names.insert(remote_id.clone(), name);
            self.sections.insert(remote_id, section_id);
        }
        found.sort_by_key(|section| section.set.position.unwrap_or(0));
        for section in found {
            // Its tasks were deleted or moved too, which we hear about by themselves.
            if section.deleted {
                continue;
            }
            let project = section.set.project.as_ref();
            let Some(Some(project_id)) = project.and_then(|id| self.places.get(id)) else {
                continue;
            };
            let Some(name) = shorten(section.set.name.as_deref().unwrap_or_default(), 120) else {
                continue;
            };
            let mut known = self.sections.get(&section.id).cloned();
            if let Some(Some(id)) = &known
                && self.sync.is_here()
            {
                let place: Option<String> =
                    sqlx::query_scalar("SELECT project_id FROM sections WHERE id = $1")
                        .bind(id)
                        .fetch_optional(&mut *conn)
                        .await?;
                // It was moved there, which isn't possible here. Its tasks go to another one.
                if place.as_ref() != Some(project_id) {
                    known = None;
                }
            }
            let id = match known {
                Some(Some(id)) => {
                    if self.sync.is_here() && self.names.get(&section.id) != Some(&name) {
                        sqlx::query("UPDATE sections SET name = $1 WHERE id = $2")
                            .bind(&name)
                            .bind(&id)
                            .execute(&mut *conn)
                            .await?;
                        self.changed.insert(project_id.clone());
                    }
                    Some(id)
                }
                // Someone deleted it here.
                Some(None) => None,
                None => {
                    let found: Option<String> = sqlx::query_scalar(
                        "SELECT id FROM sections WHERE project_id = $1 AND (id = $2 OR name = $3)
                         ORDER BY CASE WHEN id = $2 THEN 0 ELSE 1 END, position LIMIT 1",
                    )
                    .bind(project_id)
                    .bind(&section.id)
                    .bind(&name)
                    .fetch_optional(&mut *conn)
                    .await?;
                    match found {
                        Some(id) => Some(id),
                        None if !self.sync.is_here() => continue,
                        None => {
                            self.changed.insert(project_id.clone());
                            let id = self.free_id(conn, "sections", &section.id).await?;
                            Some(projects::insert_section(conn, id, project_id, &name).await?)
                        }
                    }
                }
            };
            sqlx::query(
                "INSERT INTO sync_sections (sync_id, remote_id, section_id, name)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (sync_id, remote_id) DO UPDATE SET section_id = $3, name = $4",
            )
            .bind(&self.sync.id)
            .bind(&section.id)
            .bind(&id)
            .bind(&name)
            .execute(&mut *conn)
            .await?;
            self.names.insert(section.id.clone(), name);
            self.sections.insert(section.id, id);
        }
        Ok(())
    }

    /// What these became here, and how they were the last time.
    async fn known(&self, conn: &mut Conn, items: &[TaskChange]) -> Result<Known> {
        let mut found = HashMap::new();
        // One by one is slow for everything at once, and all is for a few.
        if items.len() > 100 {
            let rows: Vec<(String, String, String)> = sqlx::query_as(
                "SELECT remote_id, task_id, base FROM sync_tasks WHERE sync_id = $1",
            )
            .bind(&self.sync.id)
            .fetch_all(conn)
            .await?;
            for (remote_id, task_id, base) in rows {
                found.insert(remote_id, (task_id, read_base(&base)));
            }
            return Ok(found);
        }
        for item in items {
            if let Some(known) = self.find(conn, &item.id).await? {
                found.insert(item.id.clone(), known);
            }
        }
        Ok(found)
    }

    fn is_included(&self, project: &str) -> bool {
        matches!(self.places.get(project), Some(Some(_)))
    }

    async fn find(&self, conn: &mut Conn, remote_id: &str) -> Result<Option<(String, Base)>> {
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT task_id, base FROM sync_tasks WHERE sync_id = $1 AND remote_id = $2",
        )
        .bind(&self.sync.id)
        .bind(remote_id)
        .fetch_optional(conn)
        .await?;
        Ok(row.map(|(task_id, base)| (task_id, read_base(&base))))
    }

    async fn remember(
        &self,
        conn: &mut Conn,
        remote_id: &str,
        task_id: &str,
        base: &Base,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO sync_tasks (sync_id, remote_id, task_id, base) VALUES ($1, $2, $3, $4)
             ON CONFLICT (sync_id, remote_id) DO UPDATE SET task_id = $3, base = $4",
        )
        .bind(&self.sync.id)
        .bind(remote_id)
        .bind(task_id)
        .bind(json!(base).to_string())
        .execute(conn)
        .await?;
        Ok(())
    }

    /// The task here that something is part of there, if that is here.
    async fn parent(&self, conn: &mut Conn, base: &Base) -> Result<Option<String>> {
        let Some(parent) = &base.parent else {
            return Ok(None);
        };
        let Some((id, _)) = self.find(conn, parent).await? else {
            return Ok(None);
        };
        let is_there = tasks::find(conn, &self.sync.user_id, &id).await.is_ok();
        Ok(is_there.then_some(id))
    }

    async fn task(
        &mut self,
        conn: &mut Conn,
        item: &TaskChange,
        known: Option<&(String, Base)>,
    ) -> Result<()> {
        let user_id = self.sync.user_id.clone();
        if item.deleted
            && self.sync.is_there()
            && let Some((id, base)) = known
        {
            let task = tasks::find(conn, &user_id, id).await.ok();
            let stays = match &task {
                Some(task) => self.reason_to_keep(conn, task).await?.is_some(),
                None => false,
            };
            if !self.sync.is_here() || !self.sync.deletes.0 || stays {
                let gone = Base {
                    gone: true,
                    ..base.clone()
                };
                self.remember(conn, &item.id, id, &gone).await?;
                if stays && let Some(task) = task {
                    let name =
                        shorten(&crate::notify::plain_name(&task.content), 60).unwrap_or_default();
                    let remark = format!("“{name}” was deleted there. It stays here");
                    self.counts.remarks.push(remark);
                }
                return Ok(());
            }
        }
        if item.deleted {
            let included = |known: &&(String, Base)| self.is_included(&known.1.project);
            let Some((id, _)) = known.filter(|_| self.sync.deletes.0).filter(included) else {
                return Ok(());
            };
            if let Ok(task) = tasks::find(conn, &user_id, id).await {
                if let Some(reason) = self.reason_to_keep(conn, &task).await? {
                    let name =
                        shorten(&crate::notify::plain_name(&task.content), 60).unwrap_or_default();
                    let remark = format!("“{name}” was deleted there. It stays here, {reason}");
                    self.counts.remarks.push(remark);
                } else {
                    self.deleted.extend(open_below(conn, id).await?);
                    if self.deleted.len() > self.toll.deleted {
                        return Err(anyhow::anyhow!("a sync deletes more than it told").into());
                    }
                    self.changed.insert(task.project_id.clone());
                    // Otherwise it would look like someone deleted it here.
                    let sql = format!(
                        "DELETE FROM imported_tasks WHERE task_id IN {} AND project_id IN
                            (SELECT project_id FROM imports WHERE user_id = $2)",
                        tasks::tree("$1")
                    );
                    sqlx::query(sqlx::AssertSqlSafe(sql))
                        .bind(id)
                        .bind(&user_id)
                        .execute(&mut *conn)
                        .await?;
                    tasks::move_to_trash(conn, &user_id, task).await?;
                    self.counts.deleted += 1;
                }
            }
            // It's added again when someone undoes this there.
            sqlx::query("DELETE FROM sync_tasks WHERE sync_id = $1 AND remote_id = $2")
                .bind(&self.sync.id)
                .bind(&item.id)
                .execute(&mut *conn)
                .await?;
            return Ok(());
        }
        let there = Base::read(item, known.map(|(_, base)| base));
        if !self.sync.is_here() {
            return self.follow(conn, item, &there, known).await;
        }
        let Some(Some(project_id)) = self.places.get(&there.project).cloned() else {
            // It left what we follow, so it stays as it is until it comes back.
            if let Some((id, base)) = known.filter(|(_, base)| self.is_included(&base.project)) {
                let name = shorten(&there.name, 60).unwrap_or_default();
                let what = "moved to a project that isn't synced. It stays here";
                self.counts.remarks.push(format!("“{name}” {what}"));
                let gone = Base {
                    project: there.project,
                    ..base.clone()
                };
                self.remember(conn, &item.id, id, &gone).await?;
            }
            return Ok(());
        };
        let Some((id, mut base)) = known.cloned() else {
            if self.sync.is_there() && self.adopt(conn, item, &there).await? {
                return Ok(());
            }
            return self.first_time(conn, item, there, project_id).await;
        };
        if there == base {
            return Ok(());
        }
        if base.echo {
            // Ours, in other words.
            base.recurrence = there.recurrence.clone();
        }
        // Deleted here, or in a project that they left.
        let Ok(mut task) = tasks::find(conn, &user_id, &id).await else {
            return self.remember(conn, &item.id, &id, &there).await;
        };
        let ours = Ours::from(&task);
        self.changed.insert(task.project_id.clone());
        if base.done && !there.done && task.completed_at.is_some() {
            tasks::unfinish(conn, &task).await?;
            task.completed_at = None;
        }
        let mut input = there.changes_since(&base, &task);
        if there.has_moved(&base) {
            self.move_to(conn, &there, &project_id, &mut input).await?;
        }
        self.assign(conn, &there, &base, &task, &mut input).await?;
        // One that repeats was completed there, which has its next date already.
        let was_done = there
            .last_done_at
            .filter(|at| Some(*at) > base.last_done_at);
        if let Some(at) = was_done.filter(|_| base.recurrence.is_some() && !there.done)
            && task.last_done_at < Some(at)
        {
            tasks::insert_completion(conn, &user_id, &task, happened_ever(Some(at))).await?;
        }
        let before = task.clone();
        self.save(conn, input, &mut task, &there.name).await?;
        self.changed.insert(task.project_id.clone());
        // It repeats here in a way that they don't know, so it goes on there as well.
        let goes_on =
            self.sync.is_there() && task.recurrence.is_some() && base.recurrence.is_none();
        if there.done && !base.done && task.completed_at.is_none() {
            self.finish(conn, item, &task, goes_on).await?;
        } else if json!(before) != json!(task) || base.done != there.done {
            self.counts.updated += 1;
        }
        self.remember(conn, &item.id, &id, &there).await?;
        if self.sync.is_there() {
            let goes_on = goes_on && there.done && !base.done;
            self.absorb(conn, &item.id, &id, ours, goes_on).await?;
        }
        Ok(())
    }

    /// Why a task that was deleted there can't go here, if there is a reason.
    async fn reason_to_keep(&self, conn: &mut Conn, task: &Task) -> Result<Option<&'static str>> {
        let ours = Some(&task.project_id);
        if !self.places.values().any(|place| place.as_ref() == ours) {
            return Ok(Some("as someone moved it to another project"));
        }
        let sql = format!(
            "SELECT COUNT(*) FROM tasks WHERE id IN {} AND id NOT IN
                (SELECT task_id FROM sync_tasks WHERE sync_id = $2)",
            tasks::tree("$1")
        );
        let only_here: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(&task.id)
            .bind(&self.sync.id)
            .fetch_one(conn)
            .await?;
        Ok((only_here > 0).then_some("as it has subtasks that are only here"))
    }

    async fn finish(
        &mut self,
        conn: &mut Conn,
        item: &TaskChange,
        task: &Task,
        goes_on: bool,
    ) -> Result<()> {
        self.completed.extend(open_below(conn, &task.id).await?);
        if self.completed.len() > self.toll.completed {
            return Err(anyhow::anyhow!("a sync completes more than it told").into());
        }
        let at = happened_ever(item.set.done_at);
        let task = match goes_on {
            true => task.clone(),
            false => task.clone().for_good(),
        };
        tasks::finish(conn, &task, self.settings.now().date(), at).await?;
        tasks::insert_completion(conn, &self.sync.user_id, &task, at).await?;
        self.counts.completed += 1;
        Ok(())
    }

    /// Put a task in the same place as there.
    async fn move_to(
        &self,
        conn: &mut Conn,
        there: &Base,
        project_id: &str,
        input: &mut TaskInput,
    ) -> Result<()> {
        input.project_id = Some(project_id.to_owned());
        match self.parent(conn, there).await? {
            Some(parent) => input.parent_id = Some(Some(parent)),
            None => {
                let section = there.section.as_ref().and_then(|id| self.sections.get(id));
                input.parent_id = Some(None);
                input.section_id = Some(section.cloned().flatten());
            }
        }
        Ok(())
    }

    /// Take over what is possible. Such as nesting tasks deeper than we do isn't.
    async fn save(
        &mut self,
        conn: &mut Conn,
        input: TaskInput,
        task: &mut Task,
        name: &str,
    ) -> Result<()> {
        let before = task.clone();
        let place = (
            input.project_id.clone(),
            input.section_id.clone(),
            input.parent_id.clone(),
        );
        let user_id = &self.sync.user_id;
        let fields = TaskInput {
            project_id: None,
            section_id: None,
            parent_id: None,
            ..input
        };
        let mut problem = None;
        match fields.apply(conn, user_id, task).await {
            Ok(()) => {}
            Err(Error::Client(_, message)) => {
                *task = before.clone();
                problem = Some(message);
            }
            Err(error) => return Err(error),
        }
        let unmoved = task.clone();
        let (project_id, section_id, parent_id) = place;
        let place = TaskInput {
            project_id,
            section_id,
            parent_id,
            ..TaskInput::default()
        };
        match place.apply(conn, user_id, task).await {
            Ok(()) => {}
            Err(Error::Client(_, message)) => {
                *task = unmoved;
                problem = Some(message);
            }
            Err(error) => return Err(error),
        }
        if let Some(message) = problem {
            let name = shorten(name, 60).unwrap_or_default();
            self.counts.remarks.push(format!("“{name}”: {message}"));
        }
        if json!(before) != json!(task) {
            tasks::save(conn, task).await?;
            if task.completed_at.is_none() {
                tasks::reopen_above(conn, &task.id).await?;
            }
        }
        Ok(())
    }

    /// Something that this sync didn't see before.
    async fn first_time(
        &mut self,
        conn: &mut Conn,
        item: &TaskChange,
        there: Base,
        project_id: String,
    ) -> Result<()> {
        // Only what is still to do, the import can get the rest.
        if there.done {
            return Ok(());
        }
        let source = format!("id:{}", item.id);
        let user_id = self.sync.user_id.clone();
        let imported: Option<(String, Option<String>)> = sqlx::query_as(
            // It can have moved there since.
            "SELECT task_id, seen FROM imported_tasks WHERE source = $2 AND project_id IN
                (SELECT project_id FROM imports WHERE user_id = $3)
             ORDER BY CASE WHEN project_id = $1 THEN 0 ELSE 1 END LIMIT 1",
        )
        .bind(&project_id)
        .bind(&source)
        .bind(&user_id)
        .fetch_optional(&mut *conn)
        .await?;
        // The same task, such as one that went around several servers.
        if imported.is_none()
            && self.sync.address.is_some()
            && let Ok(task) = tasks::find(conn, &user_id, &item.id).await
        {
            self.changed.insert(task.project_id.clone());
            import::remember(conn, &project_id, &source, &task.id, false, None).await?;
            self.remember(conn, &item.id, &task.id, &there).await?;
            return self.look_here(conn, &item.id, &task.id).await;
        }
        let section = there.section.as_ref().and_then(|id| self.sections.get(id));
        let section_id = section.cloned().flatten();
        let parent = self.parent(conn, &there).await?;
        let input = TaskInput {
            content: Some(there.name.clone()),
            description: Some(there.description.clone()),
            priority: Some(there.priority),
            due_date: Some(there.due_date.clone()),
            due_time: Some(there.due_time.clone()),
            recurrence: Some(there.recurrence.clone()),
            labels: Some(there.labels.iter().cloned().collect()),
            ..TaskInput::default()
        };
        if let Some((id, seen)) = imported {
            if let Ok(task) = tasks::find(conn, &user_id, &id).await {
                self.changed.insert(task.project_id.clone());
                if task.completed_at.is_none() {
                    // What changed since the import, without what someone changed here.
                    let name = there.section.as_ref().and_then(|id| self.names.get(id));
                    let above = there.parent.as_ref().map(|id| format!("id:{id}"));
                    let is_known = above.is_none() || parent.is_some();
                    let other = There::new(&input, above, name);
                    if !self.here.contains_key(&task.project_id) {
                        let here = Here::load(conn, &user_id, &task.project_id).await?;
                        self.here.insert(task.project_id.clone(), here);
                    }
                    let here = self.here.get_mut(&task.project_id).expect("it was loaded");
                    let same = task.project_id == project_id;
                    let place = (is_known && same).then_some(parent.as_deref());
                    let fields = here.compare(&id, &other, place, seen.as_deref());
                    if !fields.is_empty() {
                        let place = (parent.as_deref(), section_id);
                        here.update(conn, &user_id, &id, &other, fields, place)
                            .await?;
                        self.counts.updated += 1;
                    }
                }
            }
            self.remember(conn, &item.id, &id, &there).await?;
            return self.look_here(conn, &item.id, &id).await;
        }
        // So that an import doesn't add it again.
        let above = there.parent.as_ref().map(|id| format!("id:{id}"));
        let section_name = there.section.as_ref().and_then(|id| self.names.get(id));
        let other = There::new(&input, above, section_name);
        let id = self.free_id(conn, "tasks", &item.id).await?;
        let mut task = Task::new(id, project_id.clone(), &user_id);
        task.created_at = happened_ever(item.set.created_at);
        let mut input = input;
        self.assign(conn, &there, &Base::default(), &task, &mut input)
            .await?;
        let mut fits = true;
        if let Err(error) = input.apply(conn, &user_id, &mut task).await {
            let Error::Client(_, message) = error else {
                return Err(error);
            };
            self.counts
                .remarks
                .push(format!("A task wasn't added: {message}"));
            return Ok(());
        }
        let place = TaskInput {
            section_id: parent.is_none().then_some(section_id),
            parent_id: parent.is_some().then_some(parent),
            ..TaskInput::default()
        };
        let plain = task.clone();
        if let Err(error) = place.apply(conn, &user_id, &mut task).await {
            let Error::Client(_, message) = error else {
                return Err(error);
            };
            task = plain;
            fits = false;
            let name = shorten(&there.name, 60).unwrap_or_default();
            self.counts.remarks.push(format!("“{name}”: {message}"));
        }
        tasks::append(conn, &mut task).await?;
        self.changed.insert(project_id.clone());
        self.counts.added += 1;
        let seen = other.seen_now(None, fits);
        import::remember(conn, &project_id, &source, &task.id, false, Some(&seen)).await?;
        self.remember(conn, &item.id, &task.id, &there).await?;
        self.look_here(conn, &item.id, &task.id).await
    }

    async fn note(&mut self, conn: &mut Conn, note: Of<format::Comment>) -> Result<()> {
        let Some(item_id) = note.set.task.as_ref().filter(|_| self.sync.is_here()) else {
            return Ok(());
        };
        let Some((task_id, _)) = self.find(conn, item_id).await? else {
            return Ok(());
        };
        let Ok(task) = tasks::find(conn, &self.sync.user_id, &task_id).await else {
            return Ok(());
        };
        let known: Option<(String, String)> = sqlx::query_as(
            "SELECT comment_id, base FROM sync_comments WHERE sync_id = $1 AND remote_id = $2",
        )
        .bind(&self.sync.id)
        .bind(&note.id)
        .fetch_optional(&mut *conn)
        .await?;
        // These don't go to a trash, so what is deleted there stays here.
        if note.deleted {
            return Ok(());
        }
        let content = note.set.text.unwrap_or_default();
        let content: String = content.chars().take(20_000).collect();
        // Such as when it only had a file.
        let Ok(content) = clean_text(&content, "Comment", 20_000) else {
            return Ok(());
        };
        if known.as_ref().is_some_and(|(_, base)| *base == content) {
            return Ok(());
        }
        let id = if let Some((id, base)) = known {
            // Unless someone changed it here. Only their own, as everywhere.
            let done = sqlx::query(
                "UPDATE comments SET content = $1 WHERE id = $2 AND content = $3
                 AND task_id = $4 AND user_id = $5",
            )
            .bind(&content)
            .bind(&id)
            .bind(base)
            .bind(&task_id)
            .bind(&self.sync.user_id)
            .execute(&mut *conn)
            .await?;
            if done.rows_affected() > 0 {
                self.changed.insert(task.project_id);
            }
            id
        } else {
            // It could be from an import.
            let same: Option<String> = sqlx::query_scalar(
                "SELECT id FROM comments WHERE task_id = $1 AND content = $2 LIMIT 1",
            )
            .bind(&task_id)
            .bind(&content)
            .fetch_optional(&mut *conn)
            .await?;
            match same {
                Some(id) => id,
                None => {
                    let id = new_id();
                    sqlx::query(
                        "INSERT INTO comments (id, content, task_id, user_id, created_at)
                         VALUES ($1, $2, $3, $4, $5)",
                    )
                    .bind(&id)
                    .bind(&content)
                    .bind(&task_id)
                    .bind(&self.sync.user_id)
                    .bind(happened_ever(note.set.at))
                    .execute(&mut *conn)
                    .await?;
                    self.changed.insert(task.project_id);
                    id
                }
            }
        };
        sqlx::query(
            "INSERT INTO sync_comments (sync_id, remote_id, comment_id, base)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (sync_id, remote_id) DO UPDATE SET base = $4",
        )
        .bind(&self.sync.id)
        .bind(&note.id)
        .bind(id)
        .bind(&content)
        .execute(conn)
        .await?;
        Ok(())
    }
}

/// The open tasks in a task here, with itself.
async fn open_below(conn: &mut Conn, id: &str) -> Result<Vec<String>> {
    let sql = format!(
        "SELECT id FROM tasks WHERE id IN {} AND completed_at IS NULL",
        tasks::tree("$1")
    );
    let ids = sqlx::query_scalar(sqlx::AssertSqlSafe(sql)).bind(id);
    Ok(ids.fetch_all(conn).await?)
}

fn read_base(text: &str) -> Base {
    let mut value: Value = serde_json::from_str(text).unwrap_or_default();
    // The first version had these next to the rest.
    for name in ["notes", "raw_labels", "due_text", "due_lang"] {
        if let Some(old) = value.as_object_mut().and_then(|base| base.remove(name)) {
            value["extra"][name] = old;
        }
    }
    serde_json::from_value(value).unwrap_or_default()
}

/// What something is part of comes before it, and what takes away comes last.
fn in_order(mut items: Vec<TaskChange>) -> Vec<TaskChange> {
    // Those of a project together, as that is loaded to compare imported ones.
    items.sort_by(|a, b| {
        let key = |item: &TaskChange| item.set.position.unwrap_or(0);
        (&a.set.project, key(a)).cmp(&(&b.set.project, key(b)))
    });
    // Only the latest, if something is mentioned twice.
    let mut ids = HashSet::new();
    items.reverse();
    items.retain(|item| ids.insert(item.id.clone()));
    items.reverse();
    let mut below: HashMap<Option<String>, Vec<TaskChange>> = HashMap::new();
    for item in items {
        let parent = item
            .set
            .parent
            .clone()
            .flatten()
            .filter(|id| ids.contains(id));
        below.entry(parent).or_default().push(item);
    }
    let mut sorted: Vec<TaskChange> = below.remove(&None).unwrap_or_default();
    let mut index = 0;
    while let Some(item) = sorted.get(index) {
        let children = below.remove(&Some(item.id.clone())).unwrap_or_default();
        sorted.extend(children);
        index += 1;
    }
    // These would be part of each other. Nothing may be skipped.
    sorted.extend(below.into_values().flatten());
    // What moved out of a task isn't completed or deleted along with it.
    sorted.sort_by_key(|item| (item.deleted, item.set.done == Some(true)));
    sorted
}

impl Of<format::Project> {
    fn is_gone(&self) -> bool {
        self.deleted || self.set.archived == Some(true)
    }

    fn name(&self) -> String {
        let name = self.set.name.as_deref().unwrap_or_default();
        shorten(name, 120).unwrap_or("Project".into())
    }

    fn color(&self) -> &str {
        let color = self.set.color.as_deref();
        let known = color.filter(|color| crate::api::COLORS.contains(color));
        known.unwrap_or("gray")
    }
}

impl Sync {
    /// The project here for one there, from an import or an earlier sync.
    async fn place_of(&self, conn: &mut Conn, remote_id: &str) -> Result<Option<String>> {
        let is_wobbo = self.address.is_some();
        place_of(conn, &self.user_id, remote_id, is_wobbo).await
    }
}

async fn place_of(
    conn: &mut Conn,
    user_id: &str,
    remote_id: &str,
    is_wobbo: bool,
) -> Result<Option<String>> {
    if let Some(id) = imported_to(conn, user_id, &format!("csv:{remote_id}")).await? {
        return Ok(Some(id));
    }
    // It started here.
    let same = is_wobbo
        && projects::require_member(conn, user_id, remote_id)
            .await
            .is_ok();
    Ok(same.then(|| remote_id.to_owned()))
}

/// Where a project was imported before, also by someone else who shares it here.
async fn imported_to(conn: &mut Conn, user_id: &str, key: &str) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT i.project_id FROM imports i
         JOIN project_members m ON m.project_id = i.project_id AND m.user_id = $1
         WHERE i.key = $2 ORDER BY CASE WHEN i.user_id = $1 THEN 0 ELSE 1 END, i.at DESC LIMIT 1",
    )
    .bind(user_id)
    .bind(key)
    .fetch_optional(conn)
    .await?)
}

/// Importing the same later goes there too.
async fn remember_import(conn: &mut Conn, user_id: &str, key: &str, id: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO imports (user_id, key, project_id, at) VALUES ($1, $2, $3, $4)
         ON CONFLICT (user_id, key, project_id) DO NOTHING",
    )
    .bind(user_id)
    .bind(key)
    .bind(id)
    .bind(now())
    .execute(conn)
    .await?;
    Ok(())
}

// Doing this all the time.

impl App {
    /// Keep all accounts up to date until the server stops.
    pub async fn keep_in_sync(self) {
        let mut running: JoinSet<()> = JoinSet::new();
        while !self.shutdown.is_cancelled() {
            let wait = match self.start_syncs(&mut running).await {
                Ok(next_at) => next_at.map_or(60_000, |at| (at - now()).clamp(50, 60_000)),
                Err(error) => {
                    tracing::warn!("failed to find what to sync: {error:?}");
                    10_000
                }
            };
            tokio::select! {
                _ = self.shutdown.cancelled() => {}
                _ = self.syncs.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
                Some(_) = running.join_next() => {
                    // Others are done soon too.
                    tokio::time::sleep(GATHER).await;
                    while running.try_join_next().is_some() {}
                }
            }
        }
        // What doesn't finish is done again, as each is either complete or nothing.
        let finish = async { while running.join_next().await.is_some() {} };
        let _ = tokio::time::timeout(Duration::from_secs(3), finish).await;
        if let Err(error) = self.store_unchanged().await {
            tracing::warn!("failed to store syncs: {error:?}");
        }
    }

    async fn store_unchanged(&self) -> Result<()> {
        let unchanged = std::mem::take(&mut *self.syncs.unchanged.lock().unwrap());
        if unchanged.is_empty() {
            return Ok(());
        }
        let mut tx = self.db.begin().await?;
        let mut solved = vec![];
        for (sync, cursor) in unchanged {
            self.sync_done(&mut tx, &sync, &cursor, sync.quiet + 1)
                .await?;
            if sync.failures > 0 {
                solved.push(sync.user_id);
            }
        }
        tx.commit().await?;
        self.hub.notify(solved);
        Ok(())
    }

    /// Start with what is due. Returns when there is more to do.
    async fn start_syncs(&self, running: &mut JoinSet<()>) -> Result<Option<i64>> {
        self.store_unchanged().await?;
        if self.options().maintenance {
            return Ok(Some(now() + 5000));
        }
        if !self.options().account_sync {
            let more = self.tell_it_is_off().await?;
            return Ok(Some(now() + if more { 0 } else { 5000 }));
        }
        // They hear it again the next time.
        let told: Option<i64> =
            sqlx::query_scalar("SELECT told_off FROM account_syncs WHERE told_off = 1 LIMIT 1")
                .fetch_optional(&self.db)
                .await?;
        if told.is_some() {
            let mut tx = self.db.begin().await?;
            sqlx::query("UPDATE account_syncs SET told_off = 0 WHERE told_off = 1")
                .execute(&mut *tx)
                .await?;
            let told: Vec<String> = sqlx::query_scalar(
                "DELETE FROM notices WHERE problem = 'sync_off' RETURNING user_id",
            )
            .fetch_all(&mut *tx)
            .await?;
            tx.commit().await?;
            self.hub.notify(told);
        }
        let free = AT_ONCE - running.len().min(AT_ONCE);
        if free == 0 {
            return Ok(None);
        }
        // Only reading is enough most of the time.
        const DUE: &str = "FROM account_syncs s JOIN users u ON u.id = s.user_id
             WHERE s.state = 'on' AND s.busy_until < $1 AND u.disabled = 0 ORDER BY s.next_at";
        let sql = format!("SELECT s.next_at {DUE} LIMIT 1");
        let next: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(now())
            .fetch_optional(&self.db)
            .await?;
        if next.is_none_or(|next| next > now()) {
            return Ok(next);
        }
        // Another server can be faster, so this checks whether it's still free.
        let sql = format!(
            "UPDATE account_syncs SET busy_until = $2
             WHERE id IN (SELECT s.id {DUE} LIMIT {free}) AND next_at <= $1 AND busy_until < $1
             RETURNING *"
        );
        let found: Vec<Sync> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(now())
            .bind(now() + BUSY_MS)
            .fetch_all(&self.db)
            .await?;
        // There can be more that is due soon after these.
        let more = (found.len() < free).then(|| now() + 1000);
        for sync in found {
            let app = self.clone();
            running.spawn(async move {
                if let Err(error) = app.sync(sync).await {
                    tracing::warn!("failed to sync: {error:?}");
                }
            });
        }
        Ok(more)
    }

    /// Sync all accounts right away, also those that wait longer after a problem. A few at a
    /// time, as accounts that are in use have to go on in between.
    pub async fn sync_all(&self) -> anyhow::Result<String> {
        const GROUP: i64 = 200;
        const ALL: &str = "FROM account_syncs WHERE id > $1 AND id <= $2";
        let (mut after, mut count, mut failed) = (String::new(), 0, 0);
        loop {
            let last: Option<String> = sqlx::query_scalar(
                "SELECT MAX(id) FROM (SELECT id FROM account_syncs WHERE id > $1 AND state = 'on'
                 AND user_id IN (SELECT id FROM users WHERE disabled = 0) ORDER BY id LIMIT $2) a",
            )
            .bind(&after)
            .bind(GROUP)
            .fetch_one(&self.db)
            .await?;
            let Some(last) = last else { break };
            let started = now();
            let done = sqlx::query(
                "UPDATE account_syncs SET next_at = $3 WHERE id > $1 AND id <= $2 AND state = 'on'
                 AND user_id IN (SELECT id FROM users WHERE disabled = 0)",
            )
            .bind(&after)
            .bind(&last)
            .bind(started)
            .execute(&self.db)
            .await?;
            count += done.rows_affected();
            self.syncs.wake.notify_one();
            // Something that takes very long goes on by itself.
            let sql = format!(
                "SELECT COUNT(*) {ALL} AND state = 'on' AND (next_at <= $3 OR busy_until > $4)
                 AND user_id IN (SELECT id FROM users WHERE disabled = 0)"
            );
            while now() < started + 120_000 {
                tokio::time::sleep(Duration::from_millis(200)).await;
                let left: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql.as_str()))
                    .bind(&after)
                    .bind(&last)
                    .bind(started)
                    .bind(now())
                    .fetch_one(&self.db)
                    .await?;
                if left == 0 || self.shutdown.is_cancelled() || !self.may_sync() {
                    break;
                }
            }
            let sql = format!("SELECT COUNT(*) {ALL} AND state = 'on' AND failures = 0");
            let fine: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .bind(&after)
                .bind(&last)
                .fetch_one(&self.db)
                .await?;
            failed += done.rows_affected().saturating_sub(fine as u64);
            if self.shutdown.is_cancelled() || !self.may_sync() {
                anyhow::bail!("Syncing was turned off before all accounts were done");
            }
            after = last;
        }
        let accounts = |count: u64| match count {
            1 => "1 account".to_owned(),
            count => format!("{count} accounts"),
        };
        Ok(match (count, failed) {
            (0, _) => "Nobody syncs with another app".into(),
            (_, 0) => format!("Synced {}", accounts(count)),
            _ => format!(
                "Synced {}, of which {failed} had a problem",
                accounts(count)
            ),
        })
    }

    /// Sync everything that is due once, for tests.
    pub async fn sync_now(&self) -> anyhow::Result<()> {
        let mut running = JoinSet::new();
        let started = self.start_syncs(&mut running).await;
        started.map_err(|error| anyhow::anyhow!("{error:?}"))?;
        while running.join_next().await.is_some() {}
        let stored = self.store_unchanged().await;
        stored.map_err(|error| anyhow::anyhow!("{error:?}"))
    }

    async fn sync(&self, sync: Sync) -> Result<()> {
        let Some(token) = decrypt(self, &sync.user_id, &sync.token)? else {
            // The secret of the server changed.
            return self.sync_failed(&sync, Failure::Refused).await;
        };
        let first = sync.synced_at.is_none().then(|| sync.user_id.clone());
        let app = self.clone();
        let work = changes::keep_actor(async move {
            changes::set_actor(&sync.user_id);
            changes::set_sync(&sync.id);
            app.sync_as_user(sync, &token).await
        });
        for project_id in work.await? {
            self.notify_project(&project_id).await?;
        }
        // They may have something twice now, also when nothing else changed.
        self.hub.notify(first);
        Ok(())
    }

    async fn sync_as_user(&self, mut sync: Sync, token: &str) -> Result<BTreeSet<String>> {
        let nothing = BTreeSet::new();
        if sync.sending.is_some() {
            // Before anything else, to recognize what we sent.
            if let Err(failure) = self.send(&sync, token).await? {
                self.sync_failed(&sync, failure).await?;
                return Ok(nothing);
            }
            let mut conn = self.db.acquire().await?;
            match find(&mut conn, &sync.user_id).await? {
                Some(latest) => sync = latest,
                None => return Ok(nothing),
            }
        }
        let settings: String = sqlx::query_scalar("SELECT settings FROM users WHERE id = $1")
            .bind(&sync.user_id)
            .fetch_one(&self.db)
            .await?;
        let cursor = sync.cursor.as_deref().filter(|_| !sync.reload.0);
        let remote = self.remote(&sync).await?;
        let answer = match remote.ask(self, token, cursor, &settings.into()).await {
            // Everything there would be different.
            Ok(Answer {
                account: Some(account),
                ..
            }) if account.id != sync.account_id => {
                let problem = "The key is for another account now, so nothing was changed";
                self.stop_sync(&sync, "failed", problem).await?;
                return Ok(nothing);
            }
            Ok(answer) => answer,
            Err(failure) => {
                self.sync_failed(&sync, failure).await?;
                return Ok(nothing);
            }
        };
        // Someone may have joined a project since. Before the rest, which ends this turn.
        let linked = self.link_people(&sync).await?;
        let failure = match self.apply_sync(&sync, answer).await {
            Ok(mut changed) => {
                changed.extend(linked);
                if sync.is_there()
                    && let Err(error) = self.send_changes(&sync, token).await
                {
                    tracing::warn!("failed to send changes of a sync {}: {error:?}", sync.id);
                    let message = "Something went wrong on this server".to_owned();
                    self.sync_failed(&sync, Failure::Temporary(message)).await?;
                }
                return Ok(changed);
            }
            // Such as when there is no room for more.
            Err(Error::Client(_, message)) => Failure::Temporary(message),
            Err(error) => {
                tracing::warn!("failed to apply a sync {}: {error:?}", sync.id);
                Failure::Temporary("Something went wrong on this server".to_owned())
            }
        };
        self.sync_failed(&sync, failure).await?;
        Ok(nothing)
    }

    /// Start to change something, unless this sync was changed or paused while the
    /// other app answered, or the server closed.
    async fn write_sync(&self, sync: &Sync) -> Result<Option<changes::Write>> {
        let mut tx = self.write().await?;
        let version: Option<i64> =
            sqlx::query_scalar("SELECT version FROM account_syncs WHERE id = $1 AND state = 'on'")
                .bind(&sync.id)
                .fetch_optional(&mut *tx)
                .await?;
        // More time for the rest, when there is much to do.
        let same = self.may_sync() && version == Some(sync.version);
        sqlx::query("UPDATE account_syncs SET busy_until = $1 WHERE id = $2")
            .bind(if same { now() + BUSY_MS } else { 0 })
            .bind(&sync.id)
            .execute(&mut *tx)
            .await?;
        if same {
            return Ok(Some(tx));
        }
        tx.commit().await?;
        Ok(None)
    }

    async fn apply_sync(&self, sync: &Sync, mut answer: Answer) -> Result<BTreeSet<String>> {
        let empty = answer.is_empty();
        // Everything doesn't include what was completed or deleted. So after loading it
        // again we go on from where we were, to not miss any of that.
        let cursor = match &sync.cursor {
            Some(cursor) if sync.reload.0 => cursor.clone(),
            _ => std::mem::take(&mut answer.cursor),
        };
        // These need to be stored before anything is sent.
        let empty = empty && !(sync.is_there() && there::has_queue(self, sync).await?);
        if empty {
            let mut unchanged = self.syncs.unchanged.lock().unwrap();
            unchanged.push((sync.clone(), cursor));
            return Ok(BTreeSet::new());
        }
        let Some(mut tx) = self.write_sync(sync).await? else {
            return Ok(BTreeSet::new());
        };
        // Someone else syncs the same project, and just sends something that we may see
        // as new otherwise. So wait until they know what became of it.
        let is_sending: Option<String> = sqlx::query_scalar(
            "SELECT s.id FROM sync_projects mine
             JOIN sync_projects p ON p.project_id = mine.project_id AND p.sync_id <> $1
             JOIN account_syncs s ON s.id = p.sync_id
             WHERE mine.sync_id = $1 AND mine.included = 1 AND p.included = 1
                AND s.state = 'on' AND s.failures < 5 AND (s.sending IS NOT NULL
                    OR EXISTS (SELECT 1 FROM sync_new n WHERE n.sync_id = s.id)) LIMIT 1",
        )
        .bind(&sync.id)
        .fetch_optional(&mut *tx)
        .await?;
        if is_sending.is_some() {
            sqlx::query("UPDATE account_syncs SET busy_until = 0, next_at = $1 WHERE id = $2")
                .bind(now() + spread(3000))
                .bind(&sync.id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            return Ok(BTreeSet::new());
        }
        let settings: String = sqlx::query_scalar("SELECT settings FROM users WHERE id = $1")
            .bind(&sync.user_id)
            .fetch_one(&mut *tx)
            .await?;
        let mut apply = Apply {
            app: self,
            sync,
            settings: settings.into(),
            places: HashMap::new(),
            sections: HashMap::new(),
            names: HashMap::new(),
            people: HashMap::new(),
            here: HashMap::new(),
            counts: Counts::default(),
            changed: BTreeSet::new(),
            toll: Toll::default(),
            deleted: HashSet::new(),
            completed: HashSet::new(),
        };
        let prepared = apply.prepare(&mut tx, &mut answer).await?;
        let known = match prepared {
            Ok(known) => known,
            Err((toll, problem)) => {
                drop(tx);
                self.hold_sync(sync, &toll, &problem).await?;
                return Ok(BTreeSet::new());
            }
        };
        // Others can change things in between. Where to go on is only stored at the
        // end, as doing a part again changes nothing.
        let all = in_order(answer.tasks);
        let mut checked = false;
        // For the limit of the day.
        let mut total = apply.toll.clone();
        for (index, items) in all.chunks(STEP).enumerate() {
            if index > 0 {
                apply.check_room(&mut tx).await?;
                tx.commit().await?;
                tokio::time::sleep(BETWEEN).await;
                let Some(next) = self.write_sync(sync).await? else {
                    return Ok(apply.changed);
                };
                tx = next;
                // Others may have changed these.
                apply.here.clear();
            }
            for (offset, item) in items.iter().enumerate() {
                let takes = item.deleted || item.set.done == Some(true);
                if takes && !checked {
                    // Others may have moved into these by now.
                    checked = true;
                    let rest = &all[index * STEP + offset..];
                    if let Some((toll, problem)) = apply.check(&mut tx, rest, &known).await? {
                        drop(tx);
                        self.hold_sync(sync, &toll, &problem).await?;
                        return Ok(apply.changed);
                    }
                    total.deleted = apply.toll.deleted;
                    total.completed = apply.toll.completed;
                }
                apply.task(&mut tx, item, known.get(&item.id)).await?;
            }
        }
        let mut notes = answer.comments.into_iter().peekable();
        while notes.peek().is_some() {
            for note in notes.by_ref().take(STEP) {
                apply.note(&mut tx, note).await?;
            }
            if notes.peek().is_some() {
                apply.check_room(&mut tx).await?;
                tx.commit().await?;
                tokio::time::sleep(BETWEEN).await;
                let Some(next) = self.write_sync(sync).await? else {
                    return Ok(apply.changed);
                };
                tx = next;
            }
        }
        apply.check_room(&mut tx).await?;
        if let Some(text) = apply.counts.describe() {
            log(&mut tx, &sync.id, &text).await?;
        }
        // Start again after the user looked at it.
        let before = match sync.confirmed {
            Some(_) => Toll::default(),
            None => apply.toll_before(),
        };
        let since = if before == Toll::default() {
            now()
        } else {
            sync.toll_since
        };
        let toll = match sync.confirmed {
            Some(_) => before,
            None => before.plus(&total),
        };
        sqlx::query(
            "UPDATE account_syncs SET toll = $1, toll_since = $2, asked = NULL, confirmed = NULL
             WHERE id = $3",
        )
        .bind(json!(toll).to_string())
        .bind(since)
        .bind(&sync.id)
        .execute(&mut *tx)
        .await?;
        if sync.is_there() && (sync.cursor.is_none() || sync.reload.0) {
            apply.loaded_all(&mut tx).await?;
        }
        self.sync_done(&mut tx, sync, &cursor, 0).await?;
        tx.commit().await?;
        self.hub.notify([sync.user_id.clone()]);
        Ok(apply.changed)
    }

    async fn sync_done(
        &self,
        conn: &mut Conn,
        sync: &Sync,
        cursor: &str,
        quiet: i64,
    ) -> Result<()> {
        let is_open = self.syncs.open.lock().unwrap().contains_key(&sync.user_id);
        let wait = match is_open {
            true => OFTEN_MS,
            false => (SELDOM_MS << (quiet / 5).min(5)).min(RARELY_MS),
        };
        let again = sync.reload.0 && sync.cursor.is_some();
        let wait = if again { 0 } else { wait };
        let done = sqlx::query(
            // Earlier when there is something to send, or when someone asked for it since this
            // one started.
            "UPDATE account_syncs SET cursor = $1, quiet = $2, synced_at = $4, next_at = CASE
                    WHEN next_at <> $7 AND next_at < $3 THEN next_at ELSE COALESCE(
                    (SELECT MIN(q.at) FROM sync_queue q WHERE q.sync_id = $5 AND q.at < $3), $3) END,
                busy_until = 0, failures = 0, problem = NULL,
                reload = 0
             WHERE id = $5 AND version = $6",
        )
        .bind(cursor)
        .bind(quiet)
        .bind(now() + spread(wait))
        .bind(now())
        .bind(&sync.id)
        .bind(sync.version)
        .bind(sync.next_at)
        .execute(&mut *conn)
        .await?;
        if done.rows_affected() > 0 {
            if sync.failures > 0 {
                notices::solved(conn, &sync.user_id, "sync").await?;
            }
            return Ok(());
        }
        // The user changed something in the meantime.
        sqlx::query("UPDATE account_syncs SET busy_until = 0 WHERE id = $1")
            .bind(&sync.id)
            .execute(conn)
            .await?;
        Ok(())
    }

    async fn sync_failed(&self, sync: &Sync, failure: Failure) -> Result<()> {
        let problem = failure.message();
        let wait = match failure {
            Failure::Refused => {
                let problem = format!(
                    "The key for {} isn't accepted anymore. It expired or was replaced. Nothing \
                     syncs until you enter a new one",
                    sync.account_name
                );
                return self.stop_sync(sync, "failed", &problem).await;
            }
            Failure::Stopped(problem) => return self.stop_sync(sync, "failed", &problem).await,
            // That is nothing to worry about.
            Failure::Wait(seconds) => {
                sqlx::query("UPDATE account_syncs SET busy_until = 0, next_at = $1 WHERE id = $2")
                    .bind(now() + spread(seconds * 1000))
                    .bind(&sync.id)
                    .execute(&self.db)
                    .await?;
                return Ok(());
            }
            Failure::Temporary(_) => (RETRY_MS << sync.failures.clamp(0, 10)).min(MAX_RETRY_MS),
        };
        let failures = sync.failures + 1;
        sqlx::query(
            "UPDATE account_syncs SET busy_until = 0, failures = $1, problem = $2, next_at = $3
             WHERE id = $4",
        )
        .bind(failures)
        .bind(&problem)
        .bind(now() + spread(wait))
        .bind(&sync.id)
        .execute(&self.db)
        .await?;
        if failures == TELL_AFTER {
            self.tell_about_sync(sync, &problem).await?;
        }
        Ok(())
    }

    /// Wait for the user to say whether this is right.
    async fn hold_sync(&self, sync: &Sync, toll: &Toll, problem: &str) -> Result<()> {
        sqlx::query("UPDATE account_syncs SET asked = $1, confirmed = NULL WHERE id = $2")
            .bind(json!(toll).to_string())
            .bind(&sync.id)
            .execute(&self.db)
            .await?;
        self.stop_sync(sync, "held", problem).await
    }

    /// Wait for the user to do something about it.
    async fn stop_sync(&self, sync: &Sync, state: &str, problem: &str) -> Result<()> {
        let done = sqlx::query(
            "UPDATE account_syncs SET busy_until = 0, state = $1, problem = $2
             WHERE id = $3 AND version = $4",
        )
        .bind(state)
        .bind(problem)
        .bind(&sync.id)
        .bind(sync.version)
        .execute(&self.db)
        .await?;
        if done.rows_affected() == 0 {
            sqlx::query("UPDATE account_syncs SET busy_until = 0 WHERE id = $1")
                .bind(&sync.id)
                .execute(&self.db)
                .await?;
            return Ok(());
        }
        self.tell_about_sync(sync, problem).await
    }

    pub(crate) fn may_sync(&self) -> bool {
        let options = self.options();
        options.account_sync && !options.maintenance
    }

    /// Tell those who use it that administrators turned it off, a few at a time.
    /// Nothing else changes, so it goes on when it's turned on again.
    async fn tell_it_is_off(&self) -> Result<bool> {
        let none: Option<i64> =
            sqlx::query_scalar("SELECT told_off FROM account_syncs WHERE told_off = 0 LIMIT 1")
                .fetch_optional(&self.db)
                .await?;
        if none.is_none() {
            return Ok(false);
        }
        let mut tx = self.write().await?;
        let found: Vec<Sync> = sqlx::query_as(
            "UPDATE account_syncs SET told_off = 1 WHERE id IN
                (SELECT id FROM account_syncs WHERE told_off = 0 LIMIT $1) RETURNING *",
        )
        .bind(TELL_AT_ONCE)
        .fetch_all(&mut *tx)
        .await?;
        let mut told = vec![];
        // Nothing changes for who paused it.
        for sync in found.iter().filter(|sync| sync.state != "paused") {
            let text = "An administrator turned off syncing on this server. All tasks stay, here \
                        and there. It goes on when it’s turned on again";
            self.tell(&mut tx, sync, "sync_off", "Syncing is turned off", text)
                .await?;
            told.push(sync.user_id.clone());
        }
        tx.commit().await?;
        self.notifications.wake();
        self.hub.notify(told);
        Ok(true)
    }

    async fn tell_about_sync(&self, sync: &Sync, problem: &str) -> Result<()> {
        let mut tx = self.write().await?;
        self.tell(&mut tx, sync, "sync", "Syncing stopped working", problem)
            .await?;
        let mail_to = notify::address_without_email(self, &mut tx, &sync.user_id).await?;
        tx.commit().await?;
        self.notifications.wake();
        if let Some(to) = mail_to {
            let details = self.last_synced(&sync.user_id).await?;
            notify::mail_sync_problem(
                self,
                to,
                "Syncing stopped working",
                problem,
                details,
                "/settings/data",
            );
        }
        self.hub.notify([sync.user_id.clone()]);
        Ok(())
    }

    /// In the panel, on their devices, and with the recent changes.
    async fn tell(
        &self,
        conn: &mut Conn,
        sync: &Sync,
        kind: &str,
        title: &str,
        text: &str,
    ) -> Result<()> {
        let problem = notify::Problem {
            kind,
            name: kind,
            title,
            text,
        };
        notify::tell_problem(self, conn, &sync.user_id, problem).await?;
        log(conn, &sync.id, text).await
    }
}

/// A bit more or less, so that not everyone comes at the same moment.
fn spread(wait: i64) -> i64 {
    let mut byte = [0];
    getrandom::fill(&mut byte).expect("system randomness is available");
    wait * (230 + i64::from(byte[0]) / 5) / 256
}

async fn log(conn: &mut Conn, sync_id: &str, text: &str) -> Result<()> {
    sqlx::query("INSERT INTO sync_log (id, sync_id, at, text) VALUES ($1, $2, $3, $4)")
        .bind(new_id())
        .bind(sync_id)
        .bind(now())
        .bind(text)
        .execute(&mut *conn)
        .await?;
    let sql = format!(
        "DELETE FROM sync_log WHERE sync_id = $1 AND id NOT IN
            (SELECT id FROM sync_log WHERE sync_id = $1 ORDER BY id DESC LIMIT {KEEP_LOG})"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(sync_id)
        .execute(conn)
        .await?;
    Ok(())
}

// Setting it up.

async fn find(conn: &mut Conn, user_id: &str) -> Result<Option<Sync>> {
    let sync = sqlx::query_as("SELECT * FROM account_syncs WHERE user_id = $1");
    Ok(sync.bind(user_id).fetch_optional(conn).await?)
}

pub async fn show(State(app): State<App>, user: User) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let Some(sync) = find(&mut conn, &user.id).await? else {
        return Ok(Json(Value::Null));
    };
    let projects: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
        "SELECT remote_id, name, included, project_id FROM sync_projects WHERE sync_id = $1
         ORDER BY name, remote_id",
    )
    .bind(&sync.id)
    .fetch_all(&mut *conn)
    .await?;
    let log: Vec<(i64, String)> = sqlx::query_as(
        "SELECT at, text FROM sync_log WHERE sync_id = $1 ORDER BY id DESC LIMIT 30",
    )
    .bind(&sync.id)
    .fetch_all(&mut *conn)
    .await?;
    let projects = projects.into_iter().map(|(id, name, included, project_id)| {
        json!({ "id": id, "name": name, "included": included != 0, "project_id": project_id })
    });
    let log = log
        .into_iter()
        .map(|(at, text)| json!({ "at": at, "text": text }));
    Ok(Json(json!({
        "account": sync.account_name,
        "address": sync.address,
        "people": people::show(&mut conn, &sync).await?,
        "state": sync.state,
        "problem": sync.problem,
        "asked": Toll::read(sync.asked.as_deref()),
        "asked_there": Sent::read(&sync).asked,
        "direction": sync.direction,
        "deletes_there": sync.deletes_there,
        "new_there": sync.new_there > 0,
        "new_projects": sync.new_projects,
        "deletes": sync.deletes,
        "synced_at": sync.synced_at,
        "next_at": sync.next_at,
        "projects": projects.collect::<Vec<_>>(),
        "log": log.collect::<Vec<_>>(),
    })))
}

fn require_on(app: &App) -> Result<()> {
    match app.options().account_sync {
        true => Ok(()),
        false => Err(Error::forbidden("Syncing is turned off on this server")),
    }
}

#[derive(Deserialize)]
pub struct Look {
    /// Leave it out to use the one we have.
    token: Option<String>,
    /// Another Wobbo server, along with the key.
    address: Option<String>,
}

/// The key to use, and what is in the account that it is for.
async fn look_at(
    app: &App,
    user: &User,
    token: Option<String>,
    address: Option<String>,
) -> Result<Found> {
    let local = delivery::allows_local(app, user.is_admin.0);
    let (token, address) = match token {
        Some(token) => {
            let address = address.map(|address| peer::clean_address(&address, local));
            (token.trim().to_owned(), address.transpose()?)
        }
        None => {
            let mut conn = app.db.acquire().await?;
            let sync = find(&mut conn, &user.id).await?;
            let sync = sync.ok_or_else(Error::not_found)?;
            let token = decrypt(app, &user.id, &sync.token)?;
            let token = token.ok_or_else(|| Error::bad("Enter the key again"))?;
            (token, sync.address)
        }
    };
    if token.is_empty() || token.len() > 200 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::bad("This isn't a key. Copy it again"));
    }
    // Before they fill in the rest.
    cipher(app)?;
    let _permit = app.webhooks.reserve_test()?;
    let remote = match address.clone() {
        Some(address) => Remote::Wobbo(Peer { address, local }),
        None => Remote::Todoist,
    };
    let answer = remote.ask(app, &token, None, &user.settings).await;
    let mut answer = answer.map_err(|failure| {
        Error::bad(match failure {
            Failure::Refused if address.is_some() => {
                "This key isn't accepted. It has to exist there, and be able to read".to_owned()
            }
            Failure::Refused => "This key isn't accepted. Copy it again".to_owned(),
            Failure::Stopped(message) => message,
            other => format!("{}. Try again later", other.message()),
        })
    })?;
    let account = answer.account.take();
    let mut account =
        account.ok_or_else(|| Error::bad("The other app didn't tell whose key this is"))?;
    if account.id == user.id {
        return Err(Error::bad("This is the key of your own account here"));
    }
    account.name = shorten(&account.name, 200).unwrap_or("Your account".into());
    Ok(Found {
        token,
        address,
        account,
        answer,
    })
}

struct Found {
    token: String,
    address: Option<String>,
    account: format::Account,
    answer: Answer,
}

#[derive(Deserialize)]
pub struct Check {
    address: String,
}

/// The same to import from it once.
pub async fn check_export(
    State(app): State<App>,
    user: User,
    Json(input): Json<Check>,
) -> Result<Json<Value>> {
    app.require_open()?;
    let _permit = app.webhooks.reserve_test()?;
    let local = delivery::allows_local(&app, user.is_admin.0);
    let (address, hello) = peer::find_export(&app, &input.address, local).await?;
    let name = hello.name.and_then(|name| shorten(&name, 100));
    Ok(Json(json!({ "address": address, "name": name })))
}

#[derive(Deserialize)]
pub struct Fetch {
    address: String,
    token: String,
}

/// Get an export from another Wobbo, for the browser to choose from. The key isn't kept.
pub async fn fetch_export(
    State(app): State<App>,
    user: User,
    Json(input): Json<Fetch>,
) -> Result<impl IntoResponse> {
    app.require_open()?;
    let _permit = app.webhooks.reserve_test()?;
    let local = delivery::allows_local(&app, user.is_admin.0);
    let body = peer::export(&app, &input.address, local, input.token.trim()).await?;
    Ok(([(header::CONTENT_TYPE, "application/json")], body))
}

/// Whether there is a Wobbo at an address that can sync, before making a key there.
pub async fn check(
    State(app): State<App>,
    user: User,
    Json(input): Json<Check>,
) -> Result<Json<Value>> {
    app.require_open()?;
    require_on(&app)?;
    let _permit = app.webhooks.reserve_test()?;
    let local = delivery::allows_local(&app, user.is_admin.0);
    let (address, hello) = peer::find(&app, &input.address, local).await?;
    let name = hello.name.and_then(|name| shorten(&name, 100));
    Ok(Json(json!({ "address": address, "name": name })))
}

/// Tell what is in the account, before choosing what to sync.
pub async fn look(
    State(app): State<App>,
    user: User,
    Json(input): Json<Look>,
) -> Result<Json<Value>> {
    app.require_open()?;
    require_on(&app)?;
    let found = look_at(&app, &user, input.token, input.address).await?;
    let (account, mut answer) = (found.account, found.answer);
    let is_wobbo = found.address.is_some();
    let mut conn = app.db.acquire().await?;
    let known: Vec<String> = sqlx::query_scalar(
        "SELECT i.source FROM imported_tasks i
         JOIN project_members m ON m.project_id = i.project_id AND m.user_id = $1",
    )
    .bind(&user.id)
    .fetch_all(&mut *conn)
    .await?;
    let known: HashSet<String> = known.into_iter().collect();
    let mut counts: HashMap<String, (usize, usize)> = HashMap::new();
    for item in &answer.tasks {
        if item.set.done == Some(true) || item.deleted {
            continue;
        }
        let project = item.set.project.clone().flatten().unwrap_or_default();
        let (all, new) = counts.entry(project).or_default();
        *all += 1;
        *new += usize::from(!known.contains(&format!("id:{}", item.id)));
    }
    answer.projects.retain(|project| !project.is_gone());
    answer
        .projects
        .sort_by_key(|p| (p.set.inbox != Some(true), p.set.position));
    let people = twice::people_in(&answer);
    let doubles = twice::find_doubles(&mut conn, &user.id).await?;
    let nobody = HashSet::new();
    let mut projects = vec![];
    for project in &answer.projects {
        let (tasks, new) = counts.get(&project.id).copied().unwrap_or_default();
        let place = place_of(&mut conn, &user.id, &project.id, is_wobbo).await?;
        let mut shared = None;
        if !is_wobbo && project.set.inbox != Some(true) {
            let people = people.get(&project.id).unwrap_or(&nobody);
            shared =
                twice::of_others(&mut conn, &user.id, &account.id, &project.id, people).await?;
        }
        // Who has the same project, for someone with one of their own.
        let mut twice = None;
        if let Some(id) = &place {
            let double = doubles.iter().find(|double| double.project_id == *id);
            let other = shared.take().filter(|shared| shared.is_same());
            twice = double.map(|double| double.owner.clone());
            twice = twice.or(other.map(|other| other.owner));
        }
        projects.push(json!({
            "twice": twice,
            // Who has it here already, and whether the user joins them.
            "shared_by": shared.as_ref().map(|shared| &shared.owner),
            "joins": shared.as_ref().is_some_and(|shared| shared.is_same()),
            "id": project.id, "name": project.name(), "color": project.color(),
            "inbox": project.set.inbox == Some(true), "tasks": tasks, "new": new,
            "project_id": place,
        }));
    }
    let here = there::only_here(&mut conn, &user.id, &answer.projects, is_wobbo).await?;
    Ok(Json(
        json!({ "account": account.name, "can_write": answer.can_write,
            "address": found.address, "projects": projects, "here": here }),
    ))
}

#[derive(Deserialize)]
pub struct Save {
    token: Option<String>,
    /// Another Wobbo server, along with the key.
    address: Option<String>,
    /// The IDs there of those to sync.
    projects: HashSet<String>,
    new_projects: bool,
    deletes: bool,
    #[serde(default)]
    direction: Direction,
    /// Delete there what is deleted here.
    #[serde(default)]
    deletes_there: bool,
    /// Add projects there that this user creates here from now on.
    #[serde(default)]
    new_there: bool,
    /// Projects that are only here, to add there.
    #[serde(default)]
    here: BTreeSet<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Direction {
    #[default]
    Here,
    There,
    Both,
}

impl Direction {
    fn name(self) -> &'static str {
        match self {
            Self::Here => "here",
            Self::There => "there",
            Self::Both => "both",
        }
    }
}

pub async fn save(
    State(app): State<App>,
    user: User,
    Json(input): Json<Save>,
) -> Result<StatusCode> {
    app.require_open()?;
    require_on(&app)?;
    let found = look_at(&app, &user, input.token, input.address).await?;
    let Found {
        token,
        address,
        account,
        answer,
    } = found;
    if input.direction != Direction::Here && !answer.can_write {
        return Err(Error::bad(
            "This key can only read. Create one that can also change tasks, or only get changes from there",
        ));
    }
    let sealed = encrypt(&app, &user.id, &token)?;
    let mut tx = app.write().await?;
    let before = find(&mut tx, &user.id).await?;
    if let Some(sync) = &before
        && (sync.account_id != account.id || sync.address.is_some() != address.is_some())
    {
        return Err(Error::bad(
            "This key is for another account. Stop the current sync first",
        ));
    }
    let id = before.as_ref().map_or_else(new_id, |sync| sync.id.clone());
    // For projects that weren't included before.
    let included: Vec<String> = sqlx::query_scalar(
        "SELECT remote_id FROM sync_projects WHERE sync_id = $1 AND included = 1",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;
    let turned = before
        .as_ref()
        .is_some_and(|sync| sync.direction != input.direction.name());
    let more = turned || input.projects.iter().any(|id| !included.contains(id));
    sqlx::query(
        "INSERT INTO account_syncs (id, user_id, token, account_id, account_name, direction,
            new_projects, deletes, state, next_at, created_at, deletes_there, new_there, address, server)
         VALUES ($1, $2, $3, $4, $5, $10, $6, $7, 'on', $8, $8, $11, $12, $13, $14)
         ON CONFLICT (user_id) DO UPDATE SET token = $3, account_name = $5, new_projects = $6,
            deletes = $7, direction = $10, deletes_there = $11, address = $13, server = $14,
            new_there = CASE WHEN $12 > 0 AND account_syncs.new_there > 0
                THEN account_syncs.new_there ELSE $12 END, state = 'on', next_at = $8, problem = NULL, failures = 0,
            quiet = 0, version = account_syncs.version + 1,
            reload = CASE WHEN account_syncs.cursor IS NULL THEN 0 WHEN $9 = 1 THEN 1
                ELSE account_syncs.reload END",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(sealed)
    .bind(&account.id)
    .bind(&account.name)
    .bind(i64::from(input.new_projects))
    .bind(i64::from(input.deletes))
    .bind(now())
    .bind(i64::from(more))
    .bind(input.direction.name())
    .bind(i64::from(input.deletes_there))
    .bind(if input.new_there && input.direction != Direction::Here {
        now()
    } else {
        0
    })
    .bind(&address)
    .bind(&answer.server)
    .execute(&mut *tx)
    .await?;
    if turned {
        // What changed before stays as it is.
        there::forget(&mut tx, &id).await?;
    }
    for project in answer.projects.iter().filter(|project| !project.is_gone()) {
        sqlx::query(
            "INSERT INTO sync_projects (sync_id, remote_id, included, name) VALUES ($1, $2, $3, $4)
             ON CONFLICT (sync_id, remote_id) DO UPDATE SET included = $3",
        )
        .bind(&id)
        .bind(&project.id)
        .bind(i64::from(input.projects.contains(&project.id)))
        .bind(project.name())
        .execute(&mut *tx)
        .await?;
    }
    if input.direction != Direction::Here {
        there::choose(&mut tx, &user.id, &id, &input.here).await?;
    }
    if before.is_none() {
        let action = "Started to sync with an account at another app";
        audit::record(&mut tx, Area::Data, &user.id, action).await?;
    }
    let solved = notices::solved(&mut tx, &user.id, "sync").await?;
    tx.commit().await?;
    app.syncs.wake.notify_one();
    if solved {
        app.hub.notify([user.id]);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Pause,
    Resume,
    /// Right away.
    Now,
    /// What we asked about is right.
    Confirm,
    /// Don't delete anything here, now and later.
    Keep,
}

#[derive(Deserialize)]
pub struct Control {
    action: Action,
}

pub async fn control(
    State(app): State<App>,
    user: User,
    Json(input): Json<Control>,
) -> Result<StatusCode> {
    // Pausing is always fine.
    if !matches!(input.action, Action::Pause) {
        require_on(&app)?;
    }
    let mut conn = app.db.acquire().await?;
    let sync = find(&mut conn, &user.id)
        .await?
        .ok_or_else(Error::not_found)?;
    drop(conn);
    let mut sent = Sent::read(&sync);
    let is_there = sent.asked.is_some();
    let change = match input.action {
        // This was about what goes there.
        Action::Confirm if is_there => {
            sent.allow();
            "state = 'on', problem = NULL WHERE state = 'held'"
        }
        Action::Keep if is_there => {
            sent.asked = None;
            "state = 'on', deletes_there = 0, version = version + 1, problem = NULL
             WHERE state = 'held'"
        }
        Action::Pause => "state = 'paused', version = version + 1 WHERE state <> 'failed'",
        Action::Resume => "state = 'on', failures = 0, problem = NULL WHERE state = 'paused'",
        Action::Keep => {
            "state = 'on', deletes = 0, version = version + 1, problem = NULL WHERE state = 'held'"
        }
        Action::Now => "quiet = 0 WHERE state = 'on'",
        Action::Confirm => "state = 'on', confirmed = asked, problem = NULL WHERE state = 'held'",
    };
    let sql =
        format!("UPDATE account_syncs SET next_at = $1, sent = $3, {change} AND user_id = $2");
    let mut tx = app.write().await?;
    let done = sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(now())
        .bind(&user.id)
        .bind(json!(sent).to_string())
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::conflict("This changed in the meantime"));
    }
    if !matches!(input.action, Action::Now) {
        notices::solved(&mut tx, &user.id, "sync").await?;
    }
    tx.commit().await?;
    app.syncs.wake.notify_one();
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Stop, and forget the key. All tasks stay.
pub async fn stop(State(app): State<App>, user: User) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let done = sqlx::query("DELETE FROM account_syncs WHERE user_id = $1")
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() > 0 {
        let action = "Stopped syncing with an account at another app";
        audit::record(&mut tx, Area::Data, &user.id, action).await?;
    }
    for problem in ["sync", "sync_off"] {
        notices::solved(&mut tx, &user.id, problem).await?;
    }
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}
