pub mod config;
mod confirm;
pub mod db;

mod account;
mod activity;
mod admin;
mod api;
mod app_sign_in;
mod assets;
pub mod audit;
mod auth;
mod bulk;
mod calendar;
mod changes;
mod delivery;
mod demo;
mod demo_accounts;
mod demo_tasks;
mod error;
mod events;
mod guests;
mod import;
mod invites;
mod jobs;
mod keys;
mod labels;
mod look;
mod mail;
mod metrics;
mod notices;
mod notify;
mod oidc;
mod options;
mod password;
mod preview;
mod problems;
mod projects;
mod push;
mod quickadd;
mod recurrence;
mod reimport;
mod sessions;
mod stats;
mod sync;
mod tasks;
mod templates;
pub mod transfer;
mod trash;
mod turns;
mod two_step;
mod waiting;
mod walls;
mod webhooks;

pub use sync::secret_file;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use anyhow::Context;
use axum::{
    Router,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::Response,
    routing::{delete, get, patch, post, put},
};
use tokio_util::sync::CancellationToken;
use tower_http::{
    classify::ServerErrorsFailureClass, compression::CompressionLayer,
    set_header::SetResponseHeaderLayer, trace::TraceLayer,
};
use tracing::{instrument::WithSubscriber, subscriber::NoSubscriber};

use crate::{
    config::Config,
    db::Db,
    error::{Error, Result},
};

/// Shared application state.
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub config: Arc<Config>,
    pub shutdown: CancellationToken,
    hub: events::Hub,
    /// Only one large request is read at a time.
    bulk: Arc<tokio::sync::Semaphore>,
    passwords: auth::Passwords,
    webhooks: delivery::Deliveries,
    syncs: sync::Syncs,
    mail: mail::Mail,
    problems: problems::Problems,
    notifications: notify::Wake,
    guests: guests::Limits,
    api: keys::Limits,
    options: options::Current,
    jobs: jobs::Running,
    cache: admin::Cache,
    started_at: i64,
}

impl App {
    /// What to do on a server without accounts, for the log.
    pub async fn first_steps(&self) -> anyhow::Result<Option<String>> {
        let mut conn = self.db.acquire().await?;
        let new = auth::needs_setup(&mut conn)
            .await
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        if !new {
            return Ok(None);
        }
        let url = &self.config.public_url;
        let by_group = !self.config.password_login && self.config.admin_by_group();
        Ok(Some(match by_group {
            true => format!("sign in at {url} as a member of an administrator group"),
            false => format!("open {url} and create the administrator account"),
        }))
    }

    pub async fn new(config: Config) -> anyhow::Result<Self> {
        let options = options::Current::new(&config);
        let app = Self {
            db: db::connect(&config.database_url).await?,
            bulk: Arc::new(tokio::sync::Semaphore::new(1)),
            passwords: auth::Passwords::new(options.clone()),
            options,
            mail: mail::Mail::new(&config)?,
            jobs: Default::default(),
            problems: Default::default(),
            cache: Default::default(),
            started_at: db::now(),
            config: Arc::new(config),
            shutdown: CancellationToken::new(),
            hub: Default::default(),
            webhooks: Default::default(),
            syncs: Default::default(),
            notifications: Default::default(),
            guests: Default::default(),
            api: Default::default(),
        };
        app.refresh_options()
            .await
            .map_err(|error| anyhow::anyhow!("failed to read the options: {error:?}"))?;
        Ok(app)
    }

    /// Start a transaction that changes something. Only one of these runs at a
    /// time, so what it reads stays true until it is done. SQLite works like
    /// that anyway, which means that both databases behave the same.
    ///
    /// Committing also queues events for webhooks, see `changes.rs`.
    async fn write(&self) -> Result<changes::Write> {
        let postgres = self.config.database_url.starts_with("postgres");
        let mut tx = match postgres {
            true => self.db.begin().await?,
            // Waits for commands first, rather than failing halfway.
            false => self.db.begin_with("BEGIN IMMEDIATE").await?,
        };
        if postgres {
            db::wait_to_write(&mut tx).await?;
        }
        Ok(changes::Write::new(tx, self.clone()))
    }

    /// Close or open the server from the command line. A server that is running
    /// notices this within seconds.
    pub async fn set_maintenance(&self, on: bool, message: &str) -> anyhow::Result<()> {
        let mut input = serde_json::Map::new();
        input.insert("maintenance".into(), on.into());
        // Not the message of the last time.
        if on {
            input.insert("maintenance_message".into(), message.into());
        }
        self.change_options(input, None)
            .await
            .map_err(|error| anyhow::anyhow!("{error:?}"))
    }

    /// Fill an empty database with examples, see `demo.rs`.
    pub async fn demo(&self, password: &str) -> anyhow::Result<Vec<&'static str>> {
        demo::fill(self, password).await
    }

    /// Make someone administrator, for when nobody is anymore.
    pub async fn make_admin(&self, email: &str) -> anyhow::Result<()> {
        let done = sqlx::query(
            "UPDATE users SET is_admin = 1, disabled = 0, demo_until = NULL
             WHERE email = $1",
        )
        .bind(email.trim().to_lowercase())
        .execute(&self.db)
        .await?;
        anyhow::ensure!(
            done.rows_affected() > 0,
            "there is no account with this email address"
        );
        self.log_command(&format!("Made {email} administrator"))
            .await
    }

    /// For an administrator who lost their phone and backup codes.
    pub async fn clear_two_step(&self, email: &str) -> anyhow::Result<()> {
        let mut tx = self.db.begin().await?;
        let id: String = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
            .bind(email.trim().to_lowercase())
            .fetch_optional(&mut *tx)
            .await?
            .context("there is no account with this email address")?;
        two_step::clear(&mut tx, &id)
            .await
            .map_err(|err| anyhow::anyhow!("{err:?}"))?;
        tx.commit().await?;
        self.log_command(&format!("Turned off two-step sign-in for {email}"))
            .await
    }

    /// Write a copy of the database to a new file, also while the server is
    /// running. That is an SQLite database, also when this one is PostgreSQL.
    pub async fn backup(&self, path: &Path) -> anyhow::Result<()> {
        anyhow::ensure!(!path.exists(), "{} exists already", path.display());
        // Only gets its name once it's complete, also when this is interrupted.
        let part = transfer::unfinished(path);
        self.write_backup(&part).await?;
        tokio::fs::rename(&part, path).await?;
        Ok(())
    }

    /// What clients are told, for tests.
    pub fn hub_changes(&self) -> tokio::sync::broadcast::Receiver<events::Change> {
        self.hub.subscribe()
    }

    /// Where a backup is. Those that the server made can go by their name.
    pub fn find_backup(&self, file: &Path) -> PathBuf {
        match self.backup_dir().map(|dir| dir.join(file)) {
            Some(kept) if !file.exists() && kept.exists() => kept,
            _ => file.to_owned(),
        }
    }

    /// Replace everything by what is in a backup, also while the server is running.
    /// Returns where a copy of what was there is, unless there was nothing.
    pub async fn restore(&self, file: &Path) -> anyhow::Result<Option<PathBuf>> {
        let kept = self.put_back(file).await?;
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        self.log_command(&format!("Restored the backup {name}"))
            .await?;
        Ok(kept)
    }

    async fn put_back(&self, file: &Path) -> anyhow::Result<Option<PathBuf>> {
        transfer::inspect(file).await?;
        let mut kept = None;
        if transfer::count(&self.db).await?.0 > 0 {
            let dir = (self.make_backup_dir().await?).context("there is no place for backups")?;
            kept = Some(dir.join(self.kept_name()));
        }
        transfer::restore(file, &self.db, &self.config.database_url, kept.as_deref())
            .with_subscriber(NoSubscriber::new())
            .await
            .context("nothing changed")?;
        Ok(kept)
    }

    /// Write one to a file that is replaced, and gone again when this fails.
    async fn write_backup(&self, part: &Path) -> anyhow::Result<()> {
        if part.exists() {
            tokio::fs::remove_file(part).await?;
        }
        // Reading whole tables takes long, which is no reason to warn about it.
        let result = transfer::back_up(&self.db, &self.config.database_url, part)
            .with_subscriber(NoSubscriber::new())
            .await;
        if result.is_err() {
            tokio::fs::remove_file(part).await.ok();
        }
        result
    }

    /// Tell everyone in a project that something changed. Call this after
    /// committing, as it needs a connection of its own.
    async fn notify_project(&self, project_id: &str) -> Result<()> {
        let mut conn = self.db.acquire().await?;
        let members = projects::member_ids(&mut conn, project_id).await?;
        self.hub.notify(members);
        Ok(())
    }

    /// Create a password reset link, for when an administrator is locked out.
    pub async fn password_reset_link(&self, email: &str) -> anyhow::Result<String> {
        let mut conn = self.db.acquire().await?;
        let id: String = sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
            .bind(email.trim().to_lowercase())
            .fetch_optional(&mut *conn)
            .await?
            .context("there is no account with this email address")?;
        let token = auth::create_reset(&mut conn, &id)
            .await
            .map_err(|err| anyhow::anyhow!("{err:?}"))?;
        drop(conn);
        self.log_command(&format!("Created a password reset link for {email}"))
            .await?;
        Ok(format!("{}/reset/{token}", self.config.public_url))
    }

    async fn log_command(&self, action: &str) -> anyhow::Result<()> {
        let mut conn = self.db.acquire().await?;
        audit::record_other(
            &mut conn,
            audit::Area::Accounts,
            options::COMMAND_LINE,
            "",
            action,
        )
        .await
        .map_err(|error| anyhow::anyhow!("{error:?}"))
    }

    pub fn router(self) -> Router {
        let api = Router::new()
            .route("/auth", get(auth::info))
            .route("/auth/register", post(auth::register))
            .route("/auth/login", post(auth::login))
            .route("/auth/logout", post(auth::logout))
            .route("/auth/app", post(app_sign_in::allow))
            .route("/auth/app/token", post(app_sign_in::exchange))
            .route("/auth/reset", post(auth::reset_password))
            .route("/auth/confirm", post(confirm::finish))
            .route("/auth/confirm/{token}", get(confirm::show))
            .route("/auth/reset/{token}", get(auth::show_reset))
            .route("/auth/forgot", post(auth::forgot_password))
            .route("/auth/sso", get(oidc::start))
            .route("/auth/sso/callback", get(oidc::callback))
            .route("/auth/demo", post(demo_accounts::open))
            .route("/auth/demo/code", post(demo_accounts::sign_in))
            .route("/me/demo/code", post(demo_accounts::create_code))
            .route("/me", patch(auth::update_me))
            .route("/me/password", post(auth::change_password))
            .route("/me/email", post(auth::change_email))
            .route(
                "/me/two-step",
                get(two_step::show)
                    .post(two_step::start)
                    .put(two_step::finish),
            )
            .route("/me/two-step/codes", post(two_step::renew_codes))
            .route("/me/two-step/off", post(two_step::turn_off))
            .route("/me/sso", post(oidc::connect).delete(oidc::disconnect))
            .route("/me/sso/confirm", post(oidc::confirm_again))
            .route("/me/delete", get(account::preview).post(account::delete))
            .route(
                "/me/sessions",
                get(sessions::list).delete(sessions::delete_others),
            )
            .route("/me/sessions/{id}", delete(sessions::delete))
            .route(
                "/me/calendar",
                post(calendar::create).delete(calendar::delete),
            )
            .route("/calendar/{file}", get(calendar::feed))
            .route("/me/keys", get(keys::list).post(keys::create))
            .route("/me/keys/{id}", delete(keys::delete))
            .route(
                "/me/sync",
                get(sync::show)
                    .put(sync::save)
                    .patch(sync::control)
                    .delete(sync::stop),
            )
            .route("/me/sync/look", post(sync::look))
            .route("/me/sync/check", post(sync::check))
            .route("/me/sync/people", put(sync::people::link))
            .route(
                "/me/doubles",
                post(sync::twice::merge).delete(sync::twice::keep),
            )
            .route("/notices", get(notices::list))
            .route("/notices/read", post(notices::read))
            .route("/me/notifications", get(notify::show))
            .route(
                "/me/notifications/ntfy",
                put(notify::save_ntfy).delete(notify::delete_ntfy),
            )
            .route(
                "/me/notifications/email",
                put(notify::save_email).delete(notify::delete_email),
            )
            .route("/me/notifications/ntfy/test", post(notify::test_ntfy))
            .route(
                "/me/notifications/push",
                put(notify::save_push).delete(notify::delete_push),
            )
            .route("/me/notifications/push/test", post(notify::test_push))
            .route("/me/notifications/later", post(notify::remind_later))
            .route(
                "/stop-mail/{token}",
                get(notify::ask_to_stop_mail).post(notify::stop_mail),
            )
            .route("/me/webhooks", get(webhooks::list).post(webhooks::create))
            .route(
                "/me/webhooks/{id}",
                patch(webhooks::update).delete(webhooks::delete),
            )
            .route("/me/webhooks/{id}/secret", post(webhooks::renew_secret))
            .route("/me/webhooks/{id}/test", post(webhooks::test))
            .route("/me/webhooks/{id}/deliveries", get(webhooks::deliveries))
            .route(
                "/me/webhooks/{id}/deliveries/{delivery}/resend",
                post(webhooks::resend),
            )
            .route("/activity", get(activity::list))
            .route("/tasks/{id}/activity", get(activity::of_task))
            .route("/stats", get(stats::stats))
            .route(
                "/import",
                post(import::import).layer(DefaultBodyLimit::max(import::MAX_BYTES)),
            )
            .route("/import/wobbo", post(sync::fetch_export))
            .route("/import/wobbo/check", post(sync::check_export))
            .route("/export", get(stats::export))
            .route("/state", get(projects::state))
            .route("/events", get(events::stream))
            .route("/projects", post(projects::create))
            .route("/projects/reorder", post(projects::reorder))
            .route(
                "/projects/{id}",
                patch(projects::update).delete(projects::delete),
            )
            .route(
                "/projects/{id}/look",
                put(look::update).layer(DefaultBodyLimit::max(look::MAX_BYTES)),
            )
            .route(
                "/projects/{id}/own-look",
                put(look::update_own)
                    .delete(look::delete_own)
                    .layer(DefaultBodyLimit::max(look::MAX_BYTES)),
            )
            .route("/projects/{id}/images/{image}", get(look::image))
            .route("/projects/{id}/members", post(projects::share))
            .route("/projects/{id}/members/{user}", delete(projects::unshare))
            .route("/projects/{id}/owner", put(projects::pass_on))
            .route(
                "/projects/{id}/invites",
                get(invites::list_for_project).post(invites::create_for_project),
            )
            .route(
                "/projects/{id}/links",
                get(guests::list).post(guests::create),
            )
            .route(
                "/links/{id}",
                patch(guests::update_link).delete(guests::delete),
            )
            .nest("/shared/{token}", guests::router(&self))
            .route("/me/walls", get(walls::list).post(walls::create))
            .route("/me/walls/{id}", put(walls::update).delete(walls::delete))
            .nest("/wall/{token}", walls::router())
            .route("/projects/{id}/sections", post(projects::create_section))
            .route(
                "/projects/{id}/sections/reorder",
                post(projects::reorder_sections),
            )
            .route(
                "/sections/{id}",
                patch(projects::update_section).delete(projects::delete_section),
            )
            .route("/tasks", post(tasks::create))
            .route("/tasks/reorder", post(tasks::reorder))
            .route("/labels", put(labels::save).delete(labels::delete))
            .route(
                "/templates/use",
                post(templates::use_template)
                    .layer(DefaultBodyLimit::max(templates::MAX_USE_BYTES)),
            )
            .route("/templates/source/{project}", get(templates::source))
            .route(
                "/templates/{id}",
                put(templates::save).delete(templates::delete),
            )
            .route("/trash", get(trash::list).delete(trash::empty))
            .route("/trash/{id}", delete(trash::delete))
            .route("/tasks/completed", get(tasks::completed))
            .route(
                "/tasks/{id}",
                get(tasks::get).patch(tasks::update).delete(tasks::delete),
            )
            .route("/tasks/{id}/complete", post(tasks::complete))
            .route("/tasks/{id}/restore", post(tasks::restore))
            .route("/tasks/{id}/reopen", post(tasks::reopen))
            .route(
                "/tasks/{id}/comments",
                get(tasks::comments).post(tasks::create_comment),
            )
            .route("/comments", get(tasks::all_comments))
            .route(
                "/comments/{id}",
                patch(tasks::edit_comment).delete(tasks::delete_comment),
            )
            .route(
                "/invites",
                get(invites::list_account).post(invites::create_account),
            )
            .route(
                "/invites/{token}",
                get(invites::show).delete(invites::delete),
            )
            .route("/invites/{token}/accept", post(invites::accept))
            .route("/admin/users", get(admin::users))
            .route("/admin/statistics", get(admin::statistics))
            .route("/admin/activity", get(admin::activity))
            .route(
                "/admin/options",
                get(admin::show_options).patch(admin::change_options),
            )
            .route("/admin/log", get(audit::list))
            .route("/admin/log.csv", get(audit::export))
            .route("/admin/mail", get(mail::show))
            .route("/admin/mail/test", post(mail::test))
            .route("/admin/jobs", get(admin::show_jobs))
            .route("/admin/jobs/{name}", post(admin::run_job))
            .route("/admin/backups/{name}", get(admin::download_backup))
            .route(
                "/admin/backups/{name}/restore",
                get(admin::preview_restore).post(admin::restore_backup),
            )
            .route("/admin/sign-out", post(admin::sign_out_everyone))
            .route(
                "/admin/users/{id}",
                get(admin::show_user)
                    .patch(admin::update_user)
                    .delete(admin::delete_user),
            )
            .route("/admin/users/{id}/sign-out", post(admin::sign_out_user))
            .route("/admin/users/{id}/reset", post(admin::reset_user))
            .route("/admin/users/{id}/keep", post(demo_accounts::keep))
            .route("/admin/users/{id}/two-step", delete(two_step::clear_for))
            .layer(middleware::from_fn_with_state(
                self.clone(),
                options::during_maintenance,
            ))
            .layer(middleware::from_fn_with_state(self.clone(), same_origin))
            // Lets clients tell our responses from those of a proxy in between,
            // such as an error page while the server is down.
            .layer(middleware::from_fn_with_state(
                self.clone(),
                problems::watch,
            ))
            .layer(response_header("x-wobbo", "1"))
            .layer(no_store());

        Router::new()
            .nest("/api/v1", api::router(&self).layer(no_store()))
            .merge(
                Router::new()
                    .route(
                        sync::PATH,
                        get(sync::server::changes).post(sync::server::apply),
                    )
                    .route(sync::HELLO, get(sync::server::hello))
                    .route(sync::EXPORT, get(stats::export_with_key))
                    .layer(DefaultBodyLimit::max(sync::server::MAX_BYTES))
                    .layer(middleware::from_fn_with_state(
                        self.clone(),
                        changes::with_actor,
                    ))
                    .layer(no_store()),
            )
            .nest("/api", api)
            .route("/preview/{kind}/{token}", get(preview::show))
            // Not for what comes after this, which is cheap.
            .route_layer(middleware::from_fn_with_state(
                self.clone(),
                options::limit_requests,
            ))
            .route("/healthz", get(health))
            .route("/metrics", get(metrics::show))
            .fallback(assets::serve)
            .layer(CompressionLayer::new())
            .layer(response_header("x-content-type-options", "nosniff"))
            .layer(SetResponseHeaderLayer::if_not_present(
                header::REFERRER_POLICY,
                HeaderValue::from_static("same-origin"),
            ))
            // The other address is for importing from an account there, which goes
            // straight from the browser. See web/src/lib/import-account.ts.
            .layer(response_header(
                "content-security-policy",
                "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                 connect-src 'self' https://api.todoist.com; \
                 frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
            ))
            // Asks nginx to pass on live updates right away.
            .layer(SetResponseHeaderLayer::overriding(
                HeaderName::from_static("x-accel-buffering"),
                |response: &Response| {
                    let kind = response.headers().get(header::CONTENT_TYPE)?;
                    let live = kind.as_bytes().starts_with(b"text/event-stream");
                    live.then(|| HeaderValue::from_static("no"))
                },
            ))
            .layer(TraceLayer::new_for_http().on_failure(log_failure))
            .layer(middleware::from_fn_with_state(
                self.clone(),
                changes::with_actor,
            ))
            .with_state(self)
    }
}

/// Being closed for maintenance is no failure.
fn log_failure(failure: ServerErrorsFailureClass, latency: Duration, _: &tracing::Span) {
    if !matches!(failure, ServerErrorsFailureClass::StatusCode(status) if status == 503) {
        tracing::error!(
            "response failed: {failure} after {} ms",
            latency.as_millis()
        );
    }
}

/// Whether the server works, including its database.
async fn health(State(app): State<App>) -> (StatusCode, &'static str) {
    let ask = sqlx::query("SELECT 1").execute(&app.db);
    // Whoever asks doesn't wait forever either. The log has the reason.
    match tokio::time::timeout(Duration::from_secs(5), ask).await {
        Ok(Ok(_)) => (StatusCode::OK, "ok"),
        // Its only connection can be busy with making it smaller for a while.
        Err(_) if app.config.database_url.starts_with("sqlite:") => (StatusCode::OK, "busy"),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "can't reach the database"),
    }
}

/// Keep browsers and proxies from storing what the API says.
fn no_store() -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store"),
    )
}

fn response_header(name: &'static str, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(
        HeaderName::from_static(name),
        HeaderValue::from_static(value),
    )
}

/// Refuse changes requested by other websites. Together with SameSite cookies
/// this protects against cross-site request forgery.
async fn same_origin(State(app): State<App>, request: Request, next: Next) -> Result<Response> {
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    if !safe && !is_same_origin(&app, request.headers()) {
        return Err(Error::forbidden("Cross-site request refused"));
    }
    Ok(next.run(request).await)
}

fn is_same_origin(app: &App, headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin";
    }
    // Without HTTPS browsers only send this one. SameSite doesn't stop other
    // ports and subdomains then.
    let Some(origin) = headers.get(header::ORIGIN) else {
        // Not a browser.
        return true;
    };
    let origin = origin.to_str().unwrap_or_default();
    let host = origin.split_once("://").map(|(_, host)| host);
    // A proxy may have changed the host.
    let hosts = ["host", "x-forwarded-host"].map(|name| headers.get(name));
    let hosts = hosts
        .into_iter()
        .flatten()
        .filter_map(|name| name.to_str().ok());
    origin == app.config.origin() || hosts.into_iter().any(|name| Some(name) == host)
}
