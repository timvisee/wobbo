//! Options for the whole server, that administrators can change while it runs.
//! The configuration has the defaults, the database only what was changed.

use std::sync::{
    Arc, RwLock,
    atomic::{AtomicI64, Ordering},
};

use axum::{
    extract::{FromRequestParts, Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{Admin, ClientIp, network},
    config::{Config, Webhooks},
    db::{Conn, DAY_MS},
    demo_accounts,
    error::{Error, Result},
};

/// What the log says for commands on the server itself.
pub const COMMAND_LINE: &str = "Command line";

/// With less, the app itself wouldn't work anymore, also not to change this back.
const MIN_REQUESTS: i64 = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Options {
    /// What people know this server as.
    pub name: String,
    /// Shown to everyone who is signed in, unless empty.
    pub announcement: String,
    /// Shown to visitors on the sign-in page, unless empty.
    pub sign_in_text: String,
    /// Where the sign-in page links back to, such as the website around this, or empty.
    pub back_url: String,
    /// What that link says, or empty for "Back to" with the host.
    pub back_text: String,
    pub maintenance: bool,
    pub maintenance_message: String,
    pub open_signup: bool,
    /// Whether people have to open a link in an email, for a new account or address.
    /// Does nothing without a mail server.
    pub verify_email: bool,
    /// Whether links for people without an account work.
    pub guest_links: bool,
    /// Whether people can keep in sync with an account at another app.
    pub account_sync: bool,
    pub session_days: i64,
    /// Wrong passwords for an account from one address, before having to wait.
    pub max_wrong: i64,
    /// For how many minutes.
    pub wait_minutes: i64,
    /// Requests per minute from one address, or zero for no limit.
    pub max_requests: i64,
    pub webhooks: Webhooks,
    /// For those who didn't choose themselves.
    pub theme: String,
    pub accent: String,
    // Zero is no limit for these.
    pub max_projects: i64,
    pub max_tasks: i64,
    pub max_keys: i64,
    pub max_webhooks: i64,
    pub max_guest_links: i64,
    pub keep_deleted_days: i64,
    pub keep_activity_days: i64,
    pub keep_log_days: i64,
    /// How often to make a backup, or zero for never.
    pub backup_days: i64,
    pub keep_backups: i64,
    /// Whether to send an email when something on the server fails.
    pub problem_emails: bool,
    /// Who gets those, or empty for all administrators.
    pub problem_address: String,
}

impl Options {
    fn defaults(config: &Config) -> Self {
        Self {
            name: "Wobbo".into(),
            announcement: String::new(),
            sign_in_text: String::new(),
            back_url: String::new(),
            back_text: String::new(),
            maintenance: false,
            maintenance_message: String::new(),
            open_signup: config.open_signup,
            verify_email: config.verify_email,
            guest_links: true,
            account_sync: true,
            session_days: config.session_days,
            max_wrong: 10,
            wait_minutes: 15,
            max_requests: 3000,
            webhooks: config.webhooks,
            theme: "system".into(),
            accent: "green".into(),
            max_projects: 0,
            max_tasks: 0,
            max_keys: 100,
            max_webhooks: 20,
            max_guest_links: 50,
            keep_deleted_days: 30,
            keep_activity_days: 365,
            keep_log_days: 365,
            backup_days: 1,
            keep_backups: 7,
            problem_emails: true,
            problem_address: String::new(),
        }
    }

    /// The defaults with these changes, of which unknown ones are ignored.
    fn with(config: &Config, changes: &Map<String, Value>) -> serde_json::Result<Self> {
        let mut all = json!(Self::defaults(config));
        for (name, value) in changes {
            if let Some(current) = all.get_mut(name) {
                *current = value.clone();
            }
        }
        let mut options: Self = serde_json::from_value(all)?;
        // Older versions accepted less.
        if (1..MIN_REQUESTS).contains(&options.max_requests) {
            options.max_requests = MIN_REQUESTS;
        }
        Ok(options)
    }

    fn check(&self) -> Result<()> {
        let text = |value: &str, name: &str, max: usize| {
            if value.chars().count() > max {
                return Err(Error::bad(format!(
                    "{name} can have at most {max} characters"
                )));
            }
            if value.contains('\0') {
                return Err(Error::bad("This has characters that can't be saved"));
            }
            Ok(())
        };
        text(&self.name, "The name", 60)?;
        text(&self.announcement, "The announcement", 500)?;
        text(&self.sign_in_text, "The text", 1000)?;
        text(&self.back_url, "The address", 1000)?;
        text(&self.back_text, "The text", 40)?;
        // Never a script.
        let is_website = reqwest::Url::parse(&self.back_url)
            .is_ok_and(|url| ["http", "https"].contains(&url.scheme()));
        if !self.back_url.is_empty() && !is_website {
            return Err(Error::bad(
                "The address has to start with https:// or http://",
            ));
        }
        text(&self.maintenance_message, "The message", 500)?;
        text(&self.problem_address, "The address", 200)?;
        let is_address = self.problem_address.parse::<lettre::Address>().is_ok();
        if !self.problem_address.is_empty() && !is_address {
            return Err(Error::bad("This email address isn't valid"));
        }
        if self.name.trim().is_empty() {
            return Err(Error::bad("The name can't be empty"));
        }
        if !["system", "light", "dark"].contains(&self.theme.as_str()) {
            return Err(Error::bad("Unknown theme"));
        }
        if ![
            "green", "apricot", "blue", "violet", "rose", "amber", "slate",
        ]
        .contains(&self.accent.as_str())
        {
            return Err(Error::bad("Unknown color"));
        }
        for (value, name, min, max) in [
            (self.session_days, "Days to stay signed in", 1, 3650),
            (self.max_wrong, "Wrong passwords", 3, 100),
            (self.wait_minutes, "Minutes to wait", 1, 1440),
            (self.max_requests, "Requests per minute", 0, 1_000_000),
            (self.max_projects, "Projects", 0, 1_000_000),
            (self.max_tasks, "Tasks", 0, 1_000_000),
            (self.max_keys, "API keys", 0, 1_000_000),
            (self.max_webhooks, "Webhooks", 0, 1_000_000),
            (self.max_guest_links, "Guest links", 0, 1_000_000),
            (self.keep_deleted_days, "Days in the trash", 1, 3650),
            (self.keep_activity_days, "Days of activity", 7, 3650),
            (self.keep_log_days, "Days in the log", 7, 3650),
            (self.backup_days, "Days between backups", 0, 365),
            (self.keep_backups, "Backups to keep", 1, 365),
        ] {
            if !(min..=max).contains(&value) {
                return Err(Error::bad(format!(
                    "{name} must be a number from {min} to {max}"
                )));
            }
        }
        Ok(())
    }

    /// The part that everyone who is signed in gets to know.
    pub fn public(&self) -> Value {
        json!({
            "name": self.name,
            "version": env!("CARGO_PKG_VERSION"),
            "announcement": self.announcement,
            "guest_links": self.guest_links,
            "account_sync": self.account_sync,
            "theme": self.theme,
            "accent": self.accent,
            "keep_deleted_days": self.keep_deleted_days,
            "maintenance": self.closed(),
        })
    }

    /// What people get to see while it is closed, or None when it is open.
    pub fn closed(&self) -> Option<&str> {
        self.maintenance
            .then_some(match self.maintenance_message.trim() {
                "" => "This server is being worked on. It will be back soon.",
                message => message,
            })
    }

    pub fn deleted_before(&self) -> i64 {
        crate::db::now() - self.keep_deleted_days * DAY_MS
    }
}

/// The options as they are now, so that they don't have to be read each time. And
/// when a backup was last put back.
#[derive(Clone)]
pub struct Current(Arc<RwLock<Arc<Options>>>, Arc<AtomicI64>);

impl Current {
    pub fn get(&self) -> Arc<Options> {
        self.0.read().unwrap().clone()
    }

    pub fn new(config: &Config) -> Self {
        let options = Options::defaults(config);
        Self(Arc::new(RwLock::new(Arc::new(options))), Default::default())
    }
}

async fn changes(conn: &mut Conn) -> Result<Map<String, Value>> {
    let text: String = sqlx::query_scalar("SELECT value FROM server_options WHERE id = 1")
        .fetch_one(conn)
        .await?;
    Ok(serde_json::from_str(&text)?)
}

/// Whether there may be one more of something.
pub fn has_room(count: i64, adding: usize, max: i64) -> bool {
    max == 0 || count + adding as i64 <= max
}

impl App {
    pub fn options(&self) -> Arc<Options> {
        self.options.get()
    }

    /// Read the options again. They may be changed from the command line too.
    pub async fn refresh_options(&self) -> Result<()> {
        let mut conn = self.db.acquire().await?;
        let options = Options::with(&self.config, &changes(&mut conn).await?)?;
        let restored: Option<i64> =
            sqlx::query_scalar("SELECT restored_at FROM server_options WHERE id = 1")
                .fetch_one(&mut *conn)
                .await?;
        // Everything can be different after that.
        let before = self
            .options
            .1
            .swap(restored.unwrap_or(0), Ordering::Relaxed);
        if *self.options() == options && before == restored.unwrap_or(0) {
            return Ok(());
        }
        *self.options.0.write().unwrap() = Arc::new(options);
        drop(conn);
        self.hub.notify_everyone();
        self.webhooks.wake();
        self.wake_syncs();
        Ok(())
    }

    /// Change options, where null goes back to the default. Nothing changes when
    /// one of them is invalid.
    pub async fn change_options(
        &self,
        input: Map<String, Value>,
        by: Option<&crate::auth::User>,
    ) -> Result<()> {
        let mut tx = self.write().await?;
        let mut changes = changes(&mut tx).await?;
        let defaults = json!(Options::defaults(&self.config));
        let before = json!(Options::with(&self.config, &changes)?);
        for (name, value) in input {
            if defaults.get(&name).is_none() {
                return Err(Error::bad(format!("Unknown setting {name}")));
            }
            let value = match value {
                Value::String(text) => Value::String(text.trim().to_owned()),
                value => value,
            };
            let asked = value.as_i64().unwrap_or_default();
            if name == "max_requests" && (1..MIN_REQUESTS).contains(&asked) {
                return Err(Error::bad(format!(
                    "Requests per minute must be at least {MIN_REQUESTS}, or 0 for no limit"
                )));
            }
            if value.is_null() {
                changes.remove(&name);
            } else {
                changes.insert(name, value);
            }
        }
        let options =
            Options::with(&self.config, &changes).map_err(|_| Error::bad("Invalid setting"))?;
        options.check()?;
        // Nobody stays signed in for longer than this from now on, also those who
        // signed in when it was more.
        sqlx::query("UPDATE sessions SET expires_at = $1 WHERE expires_at > $1")
            .bind(crate::db::now() + options.session_days * DAY_MS)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE server_options SET value = $1 WHERE id = 1")
            .bind(json!(changes).to_string())
            .execute(&mut *tx)
            .await?;
        let after = json!(options);
        for (name, value) in after.as_object().into_iter().flatten() {
            if before[name] != *value {
                let action = match (name.as_str(), value) {
                    ("maintenance", Value::Bool(true)) => "Started maintenance".to_owned(),
                    ("maintenance", _) => "Ended maintenance".to_owned(),
                    (_, Value::String(text)) if text.is_empty() => format!("Cleared {name}"),
                    (_, Value::String(text)) => format!("Changed {name} to “{text}”"),
                    _ => format!("Changed {name} from {} to {value}", before[name]),
                };
                let action = action.replace('_', " ");
                match by {
                    Some(user) => audit::record(&mut tx, Area::Server, &user.id, &action).await?,
                    None => {
                        audit::record_other(&mut tx, Area::Server, COMMAND_LINE, "", &action)
                            .await?
                    }
                }
            }
        }
        tx.commit().await?;
        self.refresh_options().await
    }

    pub async fn describe_options(&self) -> Result<Value> {
        let mut conn = self.db.acquire().await?;
        let changes = changes(&mut conn).await?;
        Ok(json!({
            "options": *self.options(),
            "defaults": Options::defaults(&self.config),
            "changed": changes.keys().collect::<Vec<_>>(),
        }))
    }

    /// Refuse new tasks in a project that is full.
    pub async fn require_room(
        &self,
        conn: &mut Conn,
        project_id: &str,
        adding: usize,
    ) -> Result<()> {
        let demo: Option<String> = sqlx::query_scalar(
            "SELECT u.id FROM projects p JOIN users u ON u.id = p.owner_id
             WHERE p.id = $1 AND u.demo_until IS NOT NULL",
        )
        .bind(project_id)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(owner) = demo {
            let count: i64 = sqlx::query_scalar(
                "SELECT (SELECT COUNT(*) FROM tasks t JOIN projects p ON p.id = t.project_id
                     WHERE p.owner_id = $1)
                 + (SELECT COUNT(*) FROM deleted_tasks t JOIN projects p ON p.id = t.project_id
                     WHERE p.owner_id = $1)",
            )
            .bind(owner)
            .fetch_one(&mut *conn)
            .await?;
            let max = demo_accounts::MAX_TASKS;
            if !has_room(count, adding, max) {
                return Err(Error::bad(format!(
                    "A demo account can have at most {max} tasks"
                )));
            }
        }
        let max = self.options().max_tasks;
        if max == 0 {
            return Ok(());
        }
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM tasks WHERE project_id = $1 AND completed_at IS NULL",
        )
        .bind(project_id)
        .fetch_one(conn)
        .await?;
        if has_room(count, adding, max) {
            return Ok(());
        }
        Err(Error::bad(format!(
            "A project can have at most {max} open tasks on this server"
        )))
    }

    /// Refuse another project for someone who has the most already.
    pub async fn require_room_for_project(&self, conn: &mut Conn, user_id: &str) -> Result<()> {
        if self.has_room_for_project(conn, user_id).await? {
            return Ok(());
        }
        let max = self.most_projects(conn, user_id).await?;
        Err(Error::bad(format!(
            "You can have at most {max} projects on this server"
        )))
    }

    /// Zero is no limit.
    async fn most_projects(&self, conn: &mut Conn, user_id: &str) -> Result<i64> {
        let demo: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE id = $1 AND demo_until IS NOT NULL",
        )
        .bind(user_id)
        .fetch_one(conn)
        .await?;
        Ok(match (self.options().max_projects, demo) {
            (max, 0) => max,
            (0, _) => demo_accounts::MAX_PROJECTS,
            (max, _) => max.min(demo_accounts::MAX_PROJECTS),
        })
    }

    pub async fn has_room_for_project(&self, conn: &mut Conn, user_id: &str) -> Result<bool> {
        let max = self.most_projects(conn, user_id).await?;
        if max == 0 {
            return Ok(true);
        }
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM projects WHERE owner_id = $1 AND is_inbox = 0",
        )
        .bind(user_id)
        .fetch_one(conn)
        .await?;
        Ok(has_room(count, 1, max))
    }

    /// The answer to everything while there is maintenance. Clients try again
    /// later when they get this status, and keep their changes until then.
    pub fn require_open(&self) -> Result<()> {
        match self.options().closed() {
            None => Ok(()),
            Some(message) => Err(Error::Client(
                StatusCode::SERVICE_UNAVAILABLE,
                message.to_owned(),
            )),
        }
    }
}

/// Limit how much comes from one address, whatever it is.
pub async fn limit_requests(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    request: Request,
    next: Next,
) -> Result<Response> {
    let max = app.options().max_requests;
    if max > 0 {
        let key = format!("requests {}", network(&ip));
        if let Err(error) = app.guests.check(key, max as u32, 60_000) {
            let wait = [(header::RETRY_AFTER, "60")];
            return Ok((wait, error).into_response());
        }
    }
    Ok(next.run(request).await)
}

/// Keep everyone out during maintenance. Administrators can look around and use
/// their own pages, but nothing else changes in the meantime.
pub async fn during_maintenance(
    State(app): State<App>,
    request: Request,
    next: Next,
) -> Result<Response> {
    let Err(closed) = app.require_open() else {
        return Ok(next.run(request).await);
    };
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    let path = request.uri().path();
    let always = match path {
        // Tells people right away when it's over.
        "/auth" | "/events" => reads,
        // Only lets administrators in, see `start_session`.
        "/auth/login" | "/auth/logout" | "/auth/sso" | "/auth/sso/callback" => true,
        _ => path.starts_with("/admin/"),
    };
    if always {
        return Ok(next.run(request).await);
    }
    if reads {
        let (mut parts, body) = request.into_parts();
        if Admin::from_request_parts(&mut parts, &app).await.is_ok() {
            return Ok(next.run(Request::from_parts(parts, body)).await);
        }
    }
    Ok(closed.into_response())
}

/// The same for what is only used by other apps.
pub async fn during_maintenance_api(
    State(app): State<App>,
    request: Request,
    next: Next,
) -> Result<Response> {
    if request.uri().path() != "/openapi.json" {
        app.require_open()?;
    }
    Ok(next.run(request).await)
}
