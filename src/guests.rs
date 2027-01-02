//! Links that let people without an account use one project. What a guest can do
//! depends on the link. Everything here acts for whoever created the link, who
//! must still own the project, but tells guests nothing about people, comments
//! or other projects. The session of a visitor who has an account is ignored.

use std::{
    collections::HashMap,
    convert::Infallible,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{
        Arc, Mutex,
        atomic::{AtomicI64, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Path, Request, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::{get, patch, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_stream::Stream;

use crate::{
    App,
    audit::{self, Area},
    auth::{ClientIp, User, clean_text, cookie, hash_token, network, random_token},
    changes::{self, Write},
    db::{Conn, DAY_MS, Flag, client_id, happened, happened_ever, id_taken, new_id, now},
    error::{Error, Result},
    options::has_room,
    projects::{self, Project},
    tasks::{self, Task, TaskInput, nullable},
    waiting,
};

/// How long completed tasks stay in view.
const SHOW_DONE_MS: i64 = 2 * DAY_MS;
/// Repeating tasks show when they were last done.
const KEEP_DONE_MS: i64 = 2 * 366 * DAY_MS;
const MAX_CONTENT: usize = 500;
/// Members can have given it a longer name, which is still there when changing it.
const MAX_CHANGED: usize = 2000;
const MAX_DESCRIPTION: usize = 5000;
/// Open tasks in a project that were added by guests.
const MAX_OPEN: i64 = 1000;
const MAX_STREAMS: usize = 40;
const MINUTE_MS: i64 = 60_000;

// Managing links, for the owner of the project.

#[derive(sqlx::FromRow)]
struct Link {
    id: String,
    project_id: String,
    created_by: String,
    token: String,
    name: String,
    #[sqlx(try_from = "i64")]
    can_view: Flag,
    #[sqlx(try_from = "i64")]
    can_add: Flag,
    #[sqlx(try_from = "i64")]
    can_change: Flag,
    #[sqlx(try_from = "i64")]
    can_complete: Flag,
    /// Delete tasks that are checked off.
    #[sqlx(try_from = "i64")]
    can_clear: Flag,
    /// Show tasks that are checked off.
    #[sqlx(try_from = "i64")]
    show_done: Flag,
    password_hash: Option<String>,
    #[sqlx(try_from = "i64")]
    enabled: Flag,
    expires_at: Option<i64>,
    created_at: i64,
    last_used_at: Option<i64>,
}

impl Link {
    fn can(&self) -> Value {
        json!({ "view": self.can_view, "add": self.can_add, "change": self.can_change, "complete": self.can_complete, "clear": self.can_clear, "done": self.show_done })
    }

    /// For its owner.
    /// What it allows, in words.
    fn rights(&self) -> String {
        let rights = [
            (self.can_view, "see"),
            (self.can_add, "add"),
            (self.can_change, "change"),
            (self.can_complete, "check off"),
            (self.can_clear, "delete completed"),
        ];
        let rights: Vec<_> = rights
            .iter()
            .filter(|(on, _)| on.0)
            .map(|(_, name)| *name)
            .collect();
        format!("{} tasks", rights.join(", "))
    }

    fn describe(&self) -> Value {
        json!({
            "id": self.id, "token": self.token, "name": self.name, "can": self.can(),
            "has_password": self.password_hash.is_some(), "enabled": self.enabled,
            "expires_at": self.expires_at, "created_at": self.created_at, "last_used_at": self.last_used_at,
        })
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LinkInput {
    name: Option<String>,
    view: Option<bool>,
    add: Option<bool>,
    change: Option<bool>,
    complete: Option<bool>,
    clear: Option<bool>,
    /// Whether to show what is checked off, which is the default.
    done: Option<bool>,
    enabled: Option<bool>,
    #[serde(deserialize_with = "nullable")]
    password: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    expires_at: Option<Option<i64>>,
}

impl LinkInput {
    /// Apply this to a link. Passwords take a while to hash, so do that before.
    fn apply(self, link: &mut Link, password: Option<Option<String>>) -> Result<()> {
        if let Some(name) = self.name {
            link.name = clean_text(&name, "Name", 100)?;
        }
        for (field, value) in [
            (&mut link.can_view, self.view),
            (&mut link.can_add, self.add),
            (&mut link.can_change, self.change),
            (&mut link.can_complete, self.complete),
            (&mut link.can_clear, self.clear),
            (&mut link.show_done, self.done),
            (&mut link.enabled, self.enabled),
        ] {
            field.0 = value.unwrap_or(field.0);
        }
        if !link.can_view.0 && (link.can_change.0 || link.can_complete.0 || link.can_clear.0) {
            return Err(Error::bad(
                "Changing, checking off and deleting tasks requires seeing them",
            ));
        }
        if link.can_clear.0 && !link.show_done.0 {
            return Err(Error::bad(
                "Deleting tasks that are checked off requires seeing those",
            ));
        }
        if !link.can_view.0 && !link.can_add.0 {
            return Err(Error::bad("Choose what people can do with the link"));
        }
        if let Some(expires_at) = self.expires_at {
            if expires_at.is_some_and(|at| at <= now()) {
                return Err(Error::bad("Choose a time in the future"));
            }
            link.expires_at = expires_at;
        }
        if let Some(password) = password {
            link.password_hash = password;
        }
        Ok(())
    }

    async fn hash_password(&self, app: &App, user: &User) -> Result<Option<Option<String>>> {
        let Some(Some(password)) = &self.password else {
            return Ok(self.password.as_ref().map(|_| None));
        };
        let password = password.trim();
        // The link is a secret already, so this can be something easy to tell.
        if !(4..=256).contains(&password.chars().count()) {
            return Err(Error::bad("Use a password of at least 4 characters"));
        }
        // This takes a while, and signing in has to wait for it.
        app.guests
            .check(format!("hash {}", user.id), 30, MINUTE_MS)?;
        Ok(Some(Some(app.passwords.hash_any(password).await?)))
    }
}

async fn store(conn: &mut Conn, link: &Link) -> Result<()> {
    sqlx::query(
        "INSERT INTO guest_links (id, project_id, created_by, token, name, can_view, can_add, can_change,
            can_complete, password_hash, enabled, expires_at, created_at, can_clear, show_done)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, can_view = excluded.can_view,
            can_add = excluded.can_add, can_change = excluded.can_change,
            can_complete = excluded.can_complete, password_hash = excluded.password_hash,
            enabled = excluded.enabled, expires_at = excluded.expires_at,
            can_clear = excluded.can_clear, show_done = excluded.show_done",
    )
    .bind(&link.id)
    .bind(&link.project_id)
    .bind(&link.created_by)
    .bind(&link.token)
    .bind(&link.name)
    .bind(link.can_view.0 as i64)
    .bind(link.can_add.0 as i64)
    .bind(link.can_change.0 as i64)
    .bind(link.can_complete.0 as i64)
    .bind(&link.password_hash)
    .bind(link.enabled.0 as i64)
    .bind(link.expires_at)
    .bind(link.created_at)
    .bind(link.can_clear.0 as i64)
    .bind(link.show_done.0 as i64)
    .execute(conn)
    .await?;
    Ok(())
}

pub async fn list(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<Value>>> {
    let mut conn = app.db.acquire().await?;
    projects::require_owner(&mut conn, &user.id, &project_id).await?;
    let links: Vec<Link> =
        sqlx::query_as("SELECT * FROM guest_links WHERE project_id = $1 ORDER BY created_at, id")
            .bind(&project_id)
            .fetch_all(&mut *conn)
            .await?;
    Ok(Json(links.iter().map(Link::describe).collect()))
}

pub async fn create(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
    Json(input): Json<LinkInput>,
) -> Result<Json<Value>> {
    let password = input.hash_password(&app, &user).await?;
    if !app.options().guest_links {
        return Err(Error::forbidden(
            "Guest links are turned off on this server",
        ));
    }
    let mut tx = app.write().await?;
    let project = projects::require_owner(&mut tx, &user.id, &project_id).await?;
    if project.is_inbox.0 {
        return Err(Error::bad("Your inbox can't be shared"));
    }
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM guest_links WHERE project_id = $1")
        .bind(&project_id)
        .fetch_one(&mut *tx)
        .await?;
    if !has_room(count, 1, app.options().max_guest_links) {
        return Err(Error::bad(format!(
            "A project can have at most {} guest links",
            app.options().max_guest_links
        )));
    }
    let mut link = Link {
        id: new_id(),
        project_id,
        created_by: user.id,
        token: random_token(),
        name: "Guest link".into(),
        can_view: Flag(false),
        can_add: Flag(false),
        can_change: Flag(false),
        can_complete: Flag(false),
        can_clear: Flag(false),
        show_done: Flag(true),
        password_hash: None,
        enabled: Flag(true),
        expires_at: None,
        created_at: now(),
        last_used_at: None,
    };
    input.apply(&mut link, password)?;
    store(&mut tx, &link).await?;
    let action = format!("Created a guest link to {}", link.rights());
    audit::record(&mut tx, Area::Sharing, &link.created_by, &action).await?;
    tx.commit().await?;
    Ok(Json(link.describe()))
}

/// Find a link of a project that the user owns.
async fn find_own(conn: &mut Conn, user: &User, id: &str) -> Result<Link> {
    let link: Link = sqlx::query_as("SELECT * FROM guest_links WHERE id = $1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(Error::not_found)?;
    projects::require_owner(conn, &user.id, &link.project_id).await?;
    Ok(link)
}

pub async fn update_link(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<LinkInput>,
) -> Result<Json<Value>> {
    let password = input.hash_password(&app, &user).await?;
    let mut tx = app.write().await?;
    let mut link = find_own(&mut tx, &user, &id).await?;
    input.apply(&mut link, password)?;
    store(&mut tx, &link).await?;
    let action = match link.enabled.0 {
        true => format!("Changed a guest link to {}", link.rights()),
        false => "Turned off a guest link".to_owned(),
    };
    audit::record(&mut tx, Area::Sharing, &user.id, &action).await?;
    tx.commit().await?;
    // Also reaches guests that have it open.
    app.hub.notify([user.id]);
    Ok(Json(link.describe()))
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let link = find_own(&mut tx, &user, &id).await?;
    sqlx::query("DELETE FROM guest_links WHERE id = $1")
        .bind(&link.id)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Area::Sharing, &user.id, "Deleted a guest link").await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

// Limits on what guests do, which are kept in memory.

/// How often something was done, since when, and for how long that counts.
type Count = (u32, i64, i64);

#[derive(Clone, Default)]
pub struct Limits {
    counts: Arc<Mutex<HashMap<String, Count>>>,
    /// Open streams by link.
    streams: Arc<Mutex<HashMap<String, usize>>>,
    /// When counts that are over were removed.
    cleaned: Arc<AtomicI64>,
}

impl Limits {
    pub fn check(&self, key: String, max: u32, period: i64) -> Result<()> {
        self.spend(key, 1, max, period)
    }

    /// The same for an amount of something.
    pub fn spend(&self, key: String, amount: u32, max: u32, period: i64) -> Result<()> {
        let now = now();
        let mut counts = self.counts.lock().unwrap();
        // Not each time, or many addresses at once would make this slow.
        let cleaned = self.cleaned.load(Ordering::Relaxed);
        if counts.len() > 1000 && now - cleaned > 1000 {
            self.cleaned.store(now, Ordering::Relaxed);
            counts.retain(|_, (_, since, period)| now - *since < *period);
        }
        let entry = counts.entry(key).or_insert((0, now, period));
        if now - entry.1 >= period {
            *entry = (0, now, period);
        }
        entry.0 = entry.0.saturating_add(amount);
        if entry.0 > max {
            return Err(Error::Client(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many requests, try again in a while".into(),
            ));
        }
        Ok(())
    }

    /// Count a stream until the result is dropped.
    pub fn stream(&self, key: &str) -> Result<StreamGuard> {
        let mut streams = self.streams.lock().unwrap();
        let count = streams.entry(key.to_owned()).or_default();
        if *count >= MAX_STREAMS {
            return Err(Error::Client(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many people have this open, try again later".into(),
            ));
        }
        *count += 1;
        Ok(StreamGuard(self.clone(), key.to_owned()))
    }
}

pub struct StreamGuard(Limits, String);

impl Drop for StreamGuard {
    fn drop(&mut self) {
        let mut streams = self.0.streams.lock().unwrap();
        if let Some(count) = streams.get_mut(&self.1) {
            *count -= 1;
            if *count == 0 {
                streams.remove(&self.1);
            }
        }
    }
}

/// Keep something out of search engines, and its address from other sites.
/// What a link is called for those who have it, unless it needs a password.
pub async fn name(app: &App, token: &str) -> Result<String> {
    let mut tx = app.db.begin().await?;
    let Guest { link, project, .. } = find(&mut tx, token, &HeaderMap::new()).await?;
    tx.commit().await?;
    Ok(if link.can_view.0 {
        project.name
    } else {
        link.name
    })
}

pub fn hide(headers: &mut HeaderMap) {
    headers.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

pub async fn hide_response(mut response: Response) -> Response {
    hide(response.headers_mut());
    response
}

// Using a link.

/// Answers as if links don't exist when they are turned off.
async fn when_allowed(State(app): State<App>, request: Request, next: Next) -> Result<Response> {
    if !app.options().guest_links {
        return Err(gone());
    }
    Ok(next.run(request).await)
}

pub fn router(app: &App) -> Router<App> {
    Router::new()
        .route("/", get(show))
        .route("/password", post(enter_password))
        .route("/events", get(stream))
        .route("/tasks", post(add_task))
        .route("/tasks/clear", post(clear_tasks))
        .route("/tasks/{id}", patch(change_task))
        .route("/tasks/{id}/complete", post(complete_task))
        .route("/tasks/{id}/reopen", post(reopen_task))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), when_allowed))
        .layer(middleware::map_response(hide_response))
}

/// Says the same whatever the reason is.
fn gone() -> Error {
    Error::Client(
        StatusCode::NOT_FOUND,
        "This link doesn't work anymore".into(),
    )
}

/// A link that works, with what it gives access to.
struct Guest {
    link: Link,
    project: Project,
    owner: User,
}

const COOKIE: &str = "guest";

/// Proves that someone knows the password, until it is changed.
fn pass(link: &Link, password_hash: &str) -> String {
    hash_token(&format!("{} {password_hash}", link.token))
}

/// Find a link, whether or not it has a password.
async fn find_locked(conn: &mut Conn, token: &str) -> Result<Guest> {
    let link: Link = sqlx::query_as(
        "SELECT * FROM guest_links WHERE token = $1 AND enabled = 1
         AND (expires_at IS NULL OR expires_at > $2)",
    )
    .bind(token)
    .bind(now())
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(gone)?;
    // A link is worth as much as the access that its creator has now.
    let owner = User::find(conn, &link.created_by).await?.ok_or_else(gone)?;
    let project = match projects::require_member(conn, &owner.id, &link.project_id).await {
        Err(Error::Client(..)) => return Err(gone()),
        project => project?,
    };
    if project.owner_id != owner.id || project.archived.0 {
        return Err(gone());
    }
    Ok(Guest {
        link,
        project,
        owner,
    })
}

async fn find(conn: &mut Conn, token: &str, headers: &HeaderMap) -> Result<Guest> {
    let guest = find_locked(conn, token).await?;
    if let Some(hash) = &guest.link.password_hash
        && cookie(headers, COOKIE).as_ref() != Some(&pass(&guest.link, hash))
    {
        return Err(Error::unauthorized("This link needs a password"));
    }
    Ok(guest)
}

impl Guest {
    fn require(&self, allowed: Flag, what: &str) -> Result<()> {
        allowed
            .0
            .then_some(())
            .ok_or_else(|| Error::forbidden(format!("This link doesn't allow {what} tasks")))
    }

    /// A task in this project, that the guest can see.
    async fn task(&self, conn: &mut Conn, id: &str) -> Result<Task> {
        let task = tasks::find(conn, &self.owner.id, id).await?;
        if task.project_id != self.project.id {
            return Err(Error::not_found());
        }
        // What is part of an open task stays on the page.
        let visible = task.completed_at.is_none_or(|at| at > now() - SHOW_DONE_MS)
            || tasks::is_in_open(conn, id).await?;
        visible.then_some(task).ok_or_else(Error::not_found)
    }

    /// Everything that the page shows.
    async fn view(&self, conn: &mut Conn) -> Result<Value> {
        let mut view = json!({
            "title": if self.link.can_view.0 { &self.project.name } else { &self.link.name },
            "can": self.link.can(),
            "today": self.owner.settings.now().format("%Y-%m-%d").to_string(),
            // For the day after, without a connection.
            "timezone": self.owner.settings.text("timezone").unwrap_or("UTC"),
            "accent": self.owner.settings.text("accent"),
            // Tells visitors what to think of it.
            "demo_until": self.owner.demo_until,
            "sections": [],
            "tasks": [],
        });
        if !self.link.can_view.0 {
            return Ok(view);
        }
        view["look"] = json!(self.project.look.without_image());
        let sections: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, name FROM sections WHERE project_id = $1 AND archived = 0
             ORDER BY position, id",
        )
        .bind(&self.project.id)
        .fetch_all(&mut *conn)
        .await?;
        view["sections"] = sections
            .into_iter()
            .map(|(id, name)| json!({ "id": id, "name": name }))
            .collect();
        let since = now() - SHOW_DONE_MS;
        let tasks = tasks::load_in_project(conn, &self.owner.id, &self.project.id, since).await?;
        let today = self.owner.settings.now().date().to_string();
        let hidden = waiting::hidden(conn, &self.owner.id, &today).await?;
        view["tasks"] = tasks
            .iter()
            .filter(|task| !hidden.contains(&task.id))
            .filter(|task| self.link.show_done.0 || task.completed_at.is_none())
            .map(show_task)
            .collect();
        Ok(view)
    }
}

/// What guests get to see of a task. Leaves out people and comments.
fn show_task(task: &Task) -> Value {
    json!({
        "id": task.id, "section_id": task.section_id, "parent_id": task.parent_id,
        "content": task.content, "description": task.description, "priority": task.priority,
        "due_date": task.due_date, "due_time": task.due_time, "recurrence": task.recurrence,
        "labels": task.labels, "completed_at": task.completed_at, "guest_name": task.guest_name,
    })
}

/// Limits for looking at something. Enough for a family behind one address.
fn check_reading(app: &App, link: &str, ip: &str) -> Result<()> {
    let ip = network(ip);
    app.guests.check(format!("{link} {ip}"), 300, MINUTE_MS)?;
    app.guests.check(format!("{link} all"), 2000, MINUTE_MS)
}

fn check_writing(app: &App, link: &str, ip: &str) -> Result<()> {
    let ip = network(ip);
    app.guests.check(format!("{link} {ip} w"), 120, MINUTE_MS)?;
    app.guests.check(format!("{link} all w"), 400, MINUTE_MS)
}

async fn show(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
    headers: HeaderMap,
    SignedIn(user): SignedIn,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let guest = find(&mut tx, &token, &headers).await?;
    check_reading(&app, &guest.link.id, &ip)?;
    let mut view = guest.view(&mut tx).await?;
    view["user"] = json!(user.map(|user| json!({ "id": user.id, "name": user.name })));
    tx.commit().await?;
    // Precise enough to know whether it's still in use.
    if (guest.link.last_used_at).is_none_or(|at| at < now() - MINUTE_MS) {
        sqlx::query("UPDATE guest_links SET last_used_at = $1 WHERE id = $2")
            .bind(now())
            .bind(&guest.link.id)
            .execute(&app.db)
            .await?;
    }
    Ok(Json(view))
}

#[derive(Deserialize)]
struct Password {
    password: String,
}

async fn enter_password(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
    Json(input): Json<Password>,
) -> Result<impl IntoResponse> {
    let mut conn = app.db.acquire().await?;
    let link = find_locked(&mut conn, &token).await?.link;
    drop(conn);
    let Some(hash) = &link.password_hash else {
        return Ok(StatusCode::NO_CONTENT.into_response());
    };
    let from = network(&ip);
    let keys = [
        (format!("link {} {from}", link.id), app.passwords.allowed(1)),
        (format!("links {from}"), app.passwords.allowed(5)),
        (format!("link {}", link.id), app.passwords.allowed(20)),
    ];
    let password = input.password.trim().to_owned();
    let valid = (app.passwords)
        .verify_limited(&keys, password, Some(hash.clone()))
        .await?;
    if !valid {
        tracing::warn!("wrong password for a guest link from {ip}");
        return Err(Error::forbidden("That's not the password"));
    }
    // Only sent along for this link.
    let secure = if app.config.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    let cookie = format!(
        "{COOKIE}={}; Path=/api/shared/{}; HttpOnly; SameSite=Lax; Max-Age={}{secure}",
        pass(&link, hash),
        link.token,
        90 * DAY_MS / 1000,
    );
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

/// Start changing something, for guests. Checks how much comes from an address
/// first, as only one change happens at a time.
async fn write(app: &App, ip: &str) -> Result<Write> {
    app.guests
        .check(format!("ip {}", network(ip)), 600, MINUTE_MS)?;
    app.write().await
}

async fn load_view(app: &App, token: &str, headers: &HeaderMap) -> Result<Value> {
    let mut tx = app.db.begin().await?;
    let guest = find(&mut tx, token, headers).await?;
    let view = guest.view(&mut tx).await?;
    tx.commit().await?;
    Ok(view)
}

/// Send what the page shows each time it changes. Ends when the link does.
async fn stream(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let mut conn = app.db.acquire().await?;
    let guest = find(&mut conn, &token, &headers).await?;
    drop(conn);
    check_reading(&app, &guest.link.id, &ip)?;
    let guard = app.guests.stream(&guest.link.id)?;
    let load = {
        let app = app.clone();
        move || {
            let (app, token, headers) = (app.clone(), token.clone(), headers.clone());
            async move { load_view(&app, &token, &headers).await }
        }
    };
    Ok(watch(&app, guest.owner.id, guard, load))
}

/// A stream of what `load` returns, each time that is different. Changes to other
/// projects of the owner go unnoticed that way.
pub fn watch<L, F>(
    app: &App,
    owner_id: String,
    guard: StreamGuard,
    load: L,
) -> Sse<impl Stream<Item = Result<Event, Infallible>> + use<L, F>>
where
    L: Fn() -> F + Send + 'static,
    F: Future<Output = Result<Value>> + Send + 'static,
{
    struct Watch<L> {
        changes: tokio::sync::broadcast::Receiver<crate::events::Change>,
        load: L,
        last: Option<u64>,
        ended: bool,
        _guard: StreamGuard,
    }
    let start = Watch {
        changes: app.hub.subscribe(),
        load,
        last: None,
        ended: false,
        _guard: guard,
    };
    let stream = futures_util::stream::unfold(start, move |mut watch| {
        let owner_id = owner_id.clone();
        async move {
            if watch.ended {
                return None;
            }
            loop {
                if watch.last.is_some() {
                    // Links also expire, and days end, without a change.
                    let wait = tokio::time::sleep(Duration::from_secs(20));
                    tokio::pin!(wait);
                    loop {
                        tokio::select! {
                            _ = &mut wait => break,
                            change = watch.changes.recv() => match change {
                                Ok(change) if !change.includes(&owner_id) => continue,
                                _ => {
                                    // Several often come together.
                                    tokio::time::sleep(Duration::from_millis(100)).await;
                                    watch.changes = watch.changes.resubscribe();
                                    break;
                                }
                            }
                        }
                    }
                }
                match (watch.load)().await {
                    Ok(view) => {
                        let text = view.to_string();
                        let mut hasher = DefaultHasher::new();
                        text.hash(&mut hasher);
                        let hash = Some(hasher.finish());
                        if watch.last != hash {
                            watch.last = hash;
                            return Some((Ok(Event::default().data(text)), watch));
                        }
                    }
                    Err(Error::Client(..)) => {
                        watch.ended = true;
                        return Some((Ok(Event::default().event("ended").data("")), watch));
                    }
                    Err(Error::Internal(error)) => {
                        tracing::warn!("failed to load for a stream: {error:#}");
                        watch.last = watch.last.or(Some(0));
                    }
                }
            }
        }
    });
    let stream =
        futures_util::StreamExt::take_until(stream, app.shutdown.clone().cancelled_owned());
    Sse::new(stream).keep_alive(KeepAlive::default())
}

/// What guests can say about a task.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct GuestTask {
    /// When adding, see `client_id`.
    id: Option<String>,
    at: Option<i64>,
    /// Who is adding it.
    guest_name: Option<String>,
    /// Who is changing it.
    by: Option<String>,
    parent_id: Option<String>,
    labels: Option<Vec<String>>,
    content: Option<String>,
    description: Option<String>,
    priority: Option<i64>,
    #[serde(deserialize_with = "nullable")]
    section_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    due_date: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    due_time: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    recurrence: Option<Option<String>>,
}

impl GuestTask {
    fn check(self, max_name: usize) -> Result<TaskInput> {
        let long = |text: &Option<String>, max| {
            text.as_ref().is_some_and(|text| text.chars().count() > max)
        };
        if long(&self.content, max_name) {
            return Err(Error::bad("Task name is too long"));
        }
        if long(&self.description, MAX_DESCRIPTION) {
            return Err(Error::bad("Description is too long"));
        }
        if self.labels.as_ref().is_some_and(|labels| labels.len() > 10) {
            return Err(Error::bad("A task can have at most 10 labels"));
        }
        Ok(TaskInput {
            at: self.at,
            content: self.content,
            description: self.description,
            priority: self.priority,
            section_id: self.section_id,
            parent_id: self.parent_id.map(Some),
            due_date: self.due_date,
            due_time: self.due_time,
            recurrence: self.recurrence,
            labels: self.labels,
            ..Default::default()
        })
    }
}

/// Someone with an account who opened a link, and wants to do this under their own
/// name. The link still decides on what they can do.
struct Account(Option<User>);

impl FromRequestParts<App> for Account {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        // The page asks for it, so that people can also use another name.
        if !parts.headers.contains_key("x-wobbo-user") {
            return Ok(Self(None));
        }
        signed_in(parts, app).await.map(Self)
    }
}

/// Who is signed in to this browser, if anyone.
async fn signed_in(parts: &mut Parts, app: &App) -> Result<Option<User>> {
    match User::from_request_parts(parts, app).await {
        Ok(user) => Ok(Some(user)),
        // What they did still counts, like that of any guest.
        Err(Error::Client(..)) => Ok(None),
        Err(error) => Err(error),
    }
}

struct SignedIn(Option<User>);

impl FromRequestParts<App> for SignedIn {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        signed_in(parts, app).await.map(Self)
    }
}

/// Remember who makes this change. Returns their name.
fn set_author(user: &Option<User>, name: Option<String>) -> Result<String> {
    if let Some(user) = user {
        // Activity already has their account.
        return Ok(user.name.clone());
    }
    let name = guest_name(name)?;
    changes::set_guest(&name);
    Ok(name)
}

/// What guests call themselves, if they do.
fn guest_name(name: Option<String>) -> Result<String> {
    let name = name.unwrap_or_default();
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    if name.trim().chars().count() > 40 {
        return Err(Error::bad("Your name is too long"));
    }
    Ok(name.trim().to_owned())
}

async fn add_task(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
    headers: HeaderMap,
    Account(user): Account,
    Json(mut input): Json<GuestTask>,
) -> Result<StatusCode> {
    let mut tx = write(&app, &ip).await?;
    let guest = find(&mut tx, &token, &headers).await?;
    guest.require(guest.link.can_add, "adding")?;
    check_writing(&app, &guest.link.id, &ip)?;
    if !guest.link.can_view.0 && (input.parent_id.is_some() || input.section_id.is_some()) {
        return Err(Error::forbidden("This link can't refer to what exists"));
    }
    if input.content.is_none() {
        return Err(Error::bad("Task name can't be empty"));
    }
    let id = client_id(input.id.take())?;
    // Sent before. Tells nothing about the task, which may be another one.
    let deleted = id_taken(&mut tx, "deleted_tasks", &id).await?;
    if deleted || id_taken(&mut tx, "tasks", &id).await? {
        return Ok(StatusCode::NO_CONTENT);
    }
    if let Some(parent_id) = &input.parent_id {
        guest.task(&mut tx, parent_id).await?;
    }
    let open: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM tasks
         WHERE project_id = $1 AND guest_name IS NOT NULL AND completed_at IS NULL",
    )
    .bind(&guest.project.id)
    .fetch_one(&mut *tx)
    .await?;
    if open >= MAX_OPEN {
        return Err(Error::bad("Guests can't add more tasks to this for now"));
    }
    app.require_room(&mut tx, &guest.project.id, 1).await?;
    app.guests
        .check(format!("{} add", guest.link.id), 300, 60 * MINUTE_MS)?;
    let name = set_author(&user, input.guest_name.take())?;
    let mut task = Task::new(id, guest.project.id.clone(), &guest.owner.id);
    task.created_by = user.as_ref().map(|user| user.id.clone());
    // Others may not know someone with an account who isn't in the project.
    let member = match &user {
        Some(user) => projects::require_member(&mut tx, &user.id, &guest.project.id)
            .await
            .is_ok(),
        None => false,
    };
    task.guest_name = (!member).then_some(name);
    task.created_at = happened(input.at);
    let input = input.check(MAX_CONTENT)?;
    input.apply(&mut tx, &guest.owner.id, &mut task).await?;
    tasks::append(&mut tx, &mut task).await?;
    tx.commit().await?;
    app.notify_project(&guest.project.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn change_task(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path((token, id)): Path<(String, String)>,
    headers: HeaderMap,
    Account(user): Account,
    Json(mut input): Json<GuestTask>,
) -> Result<StatusCode> {
    let mut tx = write(&app, &ip).await?;
    let guest = find(&mut tx, &token, &headers).await?;
    guest.require(guest.link.can_change, "changing")?;
    check_writing(&app, &guest.link.id, &ip)?;
    let fixed = input.id.is_some() || input.at.is_some() || input.guest_name.is_some();
    if fixed || input.parent_id.is_some() || input.labels.is_some() {
        return Err(Error::bad("Guests can't change this"));
    }
    set_author(&user, input.by.take())?;
    let mut task = guest.task(&mut tx, &id).await?;
    let input = input.check(MAX_CHANGED)?;
    input.apply(&mut tx, &guest.owner.id, &mut task).await?;
    tasks::save(&mut tx, &task).await?;
    tx.commit().await?;
    app.notify_project(&guest.project.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct GuestComplete {
    /// See `tasks::Complete`.
    due_date: Option<String>,
    at: Option<i64>,
    #[serde(default)]
    again: bool,
    by: Option<String>,
}

async fn complete_task(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path((token, id)): Path<(String, String)>,
    headers: HeaderMap,
    Account(user): Account,
    Json(input): Json<GuestComplete>,
) -> Result<StatusCode> {
    let mut tx = write(&app, &ip).await?;
    let guest = find(&mut tx, &token, &headers).await?;
    guest.require(guest.link.can_complete, "checking off")?;
    check_writing(&app, &guest.link.id, &ip)?;
    set_author(&user, input.by)?;
    let task = guest.task(&mut tx, &id).await?;
    let other_occurrence =
        task.recurrence.is_some() && input.due_date.is_some() && input.due_date != task.due_date;
    if task.completed_at.is_some() || other_occurrence {
        return Ok(StatusCode::NO_CONTENT);
    }
    let (task, at) = if input.again {
        (task.for_good(), happened_ever(input.at))
    } else {
        (task, happened(input.at))
    };
    let before = tasks::before_moving_on(&mut tx, &task).await?;
    let today = guest.owner.settings.now().date();
    let next = tasks::finish(&mut tx, &task, today, at).await?;
    if let Some(user) = &user {
        tasks::insert_completion(&mut tx, &user.id, &task, at).await?;
    }
    if let (Some(next), Some(due)) = (next, &task.due_date) {
        sqlx::query("DELETE FROM guest_completions WHERE completed_at < $1")
            .bind(now() - KEEP_DONE_MS)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO guest_completions (id, link_id, task_id, due_date, next_date, done, completed_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(new_id())
        .bind(&guest.link.id)
        .bind(&id)
        .bind(due)
        .bind(next)
        .bind(json!(before).to_string())
        .bind(at)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    app.notify_project(&guest.project.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct GuestReopen {
    /// Go back to this occurrence of a recurring task.
    due_date: Option<String>,
    by: Option<String>,
}

async fn reopen_task(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path((token, id)): Path<(String, String)>,
    headers: HeaderMap,
    Account(user): Account,
    Json(input): Json<GuestReopen>,
) -> Result<StatusCode> {
    let mut tx = write(&app, &ip).await?;
    let guest = find(&mut tx, &token, &headers).await?;
    guest.require(guest.link.can_complete, "checking off")?;
    check_writing(&app, &guest.link.id, &ip)?;
    set_author(&user, input.by)?;
    let task = guest.task(&mut tx, &id).await?;
    if task.completed_at.is_some() {
        tasks::unfinish(&mut tx, &task).await?;
    } else {
        // Only what was done with this link, unless it changed since.
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT id, done FROM guest_completions
             WHERE task_id = $1 AND link_id = $2 AND due_date = $3 AND next_date = $4",
        )
        .bind(&id)
        .bind(&guest.link.id)
        .bind(input.due_date.as_deref().unwrap_or_default())
        .bind(task.due_date.as_deref().unwrap_or_default())
        .fetch_optional(&mut *tx)
        .await?;
        let Some((completion, before)) = row else {
            return Ok(StatusCode::NO_CONTENT);
        };
        let due_date = input.due_date.as_deref().unwrap_or_default();
        tasks::go_back(
            &mut tx,
            None,
            &task,
            due_date,
            serde_json::from_str(&before)?,
        )
        .await?;
        // Whoever did it, as there is one completion for each date.
        sqlx::query("DELETE FROM completions WHERE task_id = $1 AND due_date = $2")
            .bind(&id)
            .bind(due_date)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM guest_completions WHERE id = $1")
            .bind(completion)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    app.notify_project(&guest.project.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct GuestClear {
    ids: Vec<String>,
    by: Option<String>,
}

/// Move tasks that are checked off to the trash. The owner can restore them.
async fn clear_tasks(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
    headers: HeaderMap,
    Account(user): Account,
    Json(input): Json<GuestClear>,
) -> Result<StatusCode> {
    if input.ids.len() > 500 {
        return Err(Error::bad("That's too many tasks at once"));
    }
    let mut tx = write(&app, &ip).await?;
    let guest = find(&mut tx, &token, &headers).await?;
    guest.require(guest.link.can_clear, "deleting")?;
    check_writing(&app, &guest.link.id, &ip)?;
    set_author(&user, input.by)?;
    for id in &input.ids {
        // Leaves out what is gone already, such as when this is sent twice or as
        // part of another one, and what someone took back in the meantime.
        match guest.task(&mut tx, id).await {
            Ok(task) if task.completed_at.is_some() => {
                tasks::move_to_trash(&mut tx, &guest.owner.id, task).await?;
            }
            Ok(_) | Err(Error::Client(..)) => {}
            Err(error) => return Err(error),
        }
    }
    tx.commit().await?;
    app.notify_project(&guest.project.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
