//! Keys for the public API, see `api.rs`. Users manage them while signed in, a
//! key can't be used to create others.

use std::{
    collections::{BTreeSet, HashMap},
    sync::{Arc, Mutex, OnceLock},
};

use axum::{
    Json,
    extract::{FromRequestParts, Path, Request, State},
    http::{Extensions, StatusCode, header, request::Parts},
    middleware::Next,
    response::Response,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{User, clean_text, hash_token, random_token},
    db::{Conn, Flag, new_id, now},
    demo_accounts,
    error::{Error, Result},
    options::has_room,
    projects::require_member,
};

/// Recognizable, for tools that look for leaked secrets.
const PREFIX: &str = "wobbo_";

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Add tasks, without seeing anything.
    Add,
    Read,
    Write,
}

impl TryFrom<String> for Access {
    type Error = anyhow::Error;

    fn try_from(text: String) -> anyhow::Result<Self> {
        Ok(match text.as_str() {
            "add" => Self::Add,
            "read" => Self::Read,
            "write" => Self::Write,
            _ => anyhow::bail!("unknown access {text:?}"),
        })
    }
}

impl Access {
    fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

#[derive(Debug, sqlx::FromRow)]
struct Row {
    id: String,
    user_id: String,
    name: String,
    #[sqlx(try_from = "String")]
    access: Access,
    #[sqlx(try_from = "i64")]
    all_projects: Flag,
    expires_at: Option<i64>,
    created_at: i64,
    last_used_at: Option<i64>,
}

const SELECT: &str = "SELECT k.id, k.user_id, k.name, k.access, k.all_projects, k.expires_at,
        k.created_at, k.last_used_at FROM api_keys k";

async fn scope(conn: &mut Conn, row: &Row) -> Result<Option<BTreeSet<String>>> {
    if row.all_projects.0 {
        return Ok(None);
    }
    let ids: Vec<(String,)> =
        sqlx::query_as("SELECT project_id FROM api_key_projects WHERE key_id = $1")
            .bind(&row.id)
            .fetch_all(conn)
            .await?;
    Ok(Some(ids.into_iter().map(|(id,)| id).collect()))
}

/// The key that a request was made with. Use as a handler argument to require
/// one, and then check what it allows.
#[derive(Debug)]
pub struct Key {
    pub id: String,
    pub user: User,
    pub name: String,
    pub access: Access,
    /// Projects it is limited to, if any.
    pub projects: Option<BTreeSet<String>>,
    pub expires_at: Option<i64>,
}

impl Key {
    pub fn require_read(&self) -> Result<()> {
        if self.access == Access::Add {
            return Err(Error::forbidden("This key can only add tasks"));
        }
        Ok(())
    }

    pub fn require_write(&self) -> Result<()> {
        self.require_read()?;
        if self.access != Access::Write {
            return Err(Error::forbidden("This key can only read"));
        }
        Ok(())
    }

    pub fn allows(&self, project_id: &str) -> bool {
        self.projects
            .as_ref()
            .is_none_or(|ids| ids.contains(project_id))
    }

    /// Fail as if a project doesn't exist when the key isn't meant for it.
    pub fn require_project(&self, project_id: &str) -> Result<()> {
        self.allows(project_id)
            .then_some(())
            .ok_or_else(Error::not_found)
    }
}

/// Requests that each key can make per minute. Plenty for a script that does one
/// after the other, and stops one that got stuck in a loop.
const MAX_REQUESTS: u32 = 1000;
const MINUTE: i64 = 60_000;

/// How often each key was used since when. Kept in memory.
#[derive(Clone, Default)]
pub struct Limits(Arc<Mutex<HashMap<String, (u32, i64)>>>);

/// What is left for the key of a request, once that is known.
#[derive(Clone, Default)]
struct Quota(Arc<OnceLock<(u32, i64)>>);

impl Limits {
    fn count(&self, key_id: &str, request: &Extensions) -> Result<()> {
        let quota = request.get::<Quota>();
        // Counted already, when something before the handler needed the key too.
        if quota.is_some_and(|quota| quota.0.get().is_some()) {
            return Ok(());
        }
        let now = now();
        let mut counts = self.0.lock().unwrap();
        if counts.len() > 1000 {
            counts.retain(|_, (_, since)| now - *since < MINUTE);
        }
        let entry = counts.entry(key_id.to_owned()).or_insert((0, now));
        if now - entry.1 >= MINUTE {
            *entry = (0, now);
        }
        entry.0 = entry.0.saturating_add(1);
        if let Some(quota) = quota {
            let _ = quota.0.set(*entry);
        }
        if entry.0 > MAX_REQUESTS {
            return Err(Error::Client(
                StatusCode::TOO_MANY_REQUESTS,
                format!("A key can make {MAX_REQUESTS} requests per minute, try again in a while"),
            ));
        }
        Ok(())
    }
}

/// Tell clients of the API how many requests they have left.
pub async fn show_quota(mut request: Request, next: Next) -> Response {
    let quota = Quota::default();
    request.extensions_mut().insert(quota.clone());
    let mut response = next.run(request).await;
    if let Some((count, since)) = quota.0.get() {
        // Seconds, rounded up.
        let reset = ((since + MINUTE - now()).max(0) + 999) / 1000;
        let headers = response.headers_mut();
        headers.insert("ratelimit-limit", MAX_REQUESTS.into());
        headers.insert(
            "ratelimit-remaining",
            MAX_REQUESTS.saturating_sub(*count).into(),
        );
        headers.insert("ratelimit-reset", reset.into());
        if *count > MAX_REQUESTS {
            headers.insert(header::RETRY_AFTER, reset.into());
        }
    }
    response
}

impl FromRequestParts<App> for Key {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok()?.split_once(' '))
            .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
            .map(|(_, token)| token.trim())
            .ok_or_else(|| Error::unauthorized("Send an API key as a bearer token"))?;
        let invalid = || Error::unauthorized("This API key doesn't exist or has expired");
        let mut conn = app.db.acquire().await?;
        let row: Row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT} WHERE k.token_hash = $1 AND (k.expires_at IS NULL OR k.expires_at > $2)"
        )))
        .bind(hash_token(token))
        .bind(now())
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(invalid)?;
        app.api.count(&row.id, &parts.extensions)?;
        let user = User::find(&mut conn, &row.user_id)
            .await?
            .ok_or_else(invalid)?;
        crate::demo_accounts::limit_changes(app, &user, parts)?;
        crate::changes::set_actor(&user.id);
        // Precise enough, without writing for every request.
        if row.last_used_at.is_none_or(|at| at < now() - 60_000) {
            sqlx::query("UPDATE api_keys SET last_used_at = $1 WHERE id = $2")
                .bind(now())
                .bind(&row.id)
                .execute(&mut *conn)
                .await?;
        }
        Ok(Self {
            id: row.id.clone(),
            user,
            projects: scope(&mut conn, &row).await?,
            name: row.name,
            access: row.access,
            expires_at: row.expires_at,
        })
    }
}

fn describe(row: &Row, projects: Option<BTreeSet<String>>) -> Value {
    json!({
        "id": row.id,
        "name": row.name,
        "access": row.access,
        "project_ids": projects,
        "expires_at": row.expires_at,
        "created_at": row.created_at,
        "last_used_at": row.last_used_at,
    })
}

pub async fn list(State(app): State<App>, user: User) -> Result<Json<Vec<Value>>> {
    let mut tx = app.write().await?;
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE k.user_id = $1 ORDER BY k.id DESC"
    )))
    .bind(&user.id)
    .fetch_all(&mut *tx)
    .await?;
    let mut keys = vec![];
    for row in rows {
        let projects = scope(&mut tx, &row).await?;
        keys.push(describe(&row, projects));
    }
    Ok(Json(keys))
}

#[derive(Deserialize)]
pub struct NewKey {
    name: String,
    access: Access,
    /// Limit the key to these projects.
    project_ids: Option<BTreeSet<String>>,
    expires_at: Option<i64>,
}

/// Create a key. This is the only time that the key itself is shown.
pub async fn create(
    State(app): State<App>,
    user: User,
    Json(input): Json<NewKey>,
) -> Result<Json<Value>> {
    let name = clean_text(&input.name, "Name", 100)?;
    if input.expires_at.is_some_and(|at| at <= now()) {
        return Err(Error::bad("Choose a time in the future"));
    }
    if input.project_ids.as_ref().is_some_and(BTreeSet::is_empty) {
        return Err(Error::bad("Choose at least one project"));
    }
    let mut tx = app.write().await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM api_keys WHERE user_id = $1")
        .bind(&user.id)
        .fetch_one(&mut *tx)
        .await?;
    let max = user.at_most(app.options().max_keys, demo_accounts::MAX_KEYS);
    if !has_room(count, 1, max) {
        return Err(Error::bad("You have too many keys, delete some first"));
    }
    let token = format!("{PREFIX}{}", random_token());
    let id = new_id();
    sqlx::query(
        "INSERT INTO api_keys (id, user_id, name, token_hash, access, all_projects, expires_at, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(&id)
    .bind(&user.id)
    .bind(name)
    .bind(hash_token(&token))
    .bind(input.access.name())
    .bind(input.project_ids.is_none() as i64)
    .bind(input.expires_at)
    .bind(now())
    .execute(&mut *tx)
    .await?;
    for project_id in input.project_ids.iter().flatten() {
        require_member(&mut tx, &user.id, project_id).await?;
        sqlx::query("INSERT INTO api_key_projects (key_id, project_id) VALUES ($1, $2)")
            .bind(&id)
            .bind(project_id)
            .execute(&mut *tx)
            .await?;
    }
    let action = format!(
        "Created an API key to {}, for {}",
        match input.access.name() {
            "add" => "add tasks",
            "read" => "read",
            _ => "read and write",
        },
        match input.project_ids.as_ref().map(BTreeSet::len) {
            None => "all projects".to_owned(),
            Some(1) => "1 project".to_owned(),
            Some(count) => format!("{count} projects"),
        },
    );
    audit::record(&mut tx, Area::Apps, &user.id, &action).await?;
    tx.commit().await?;
    Ok(Json(json!({ "id": id, "token": token })))
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut conn = app.db.acquire().await?;
    let done = sqlx::query("DELETE FROM api_keys WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(&user.id)
        .execute(&mut *conn)
        .await?;
    if done.rows_affected() > 0 {
        audit::record(&mut conn, Area::Apps, &user.id, "Deleted an API key").await?;
    }
    drop(conn);
    Ok(StatusCode::NO_CONTENT)
}
