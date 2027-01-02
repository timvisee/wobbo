//! What administrators can see and do: people, statistics, options and jobs.
//! They get to see how much there is, not what is in it.

use std::{collections::HashMap, sync::Arc};

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use tokio::sync::Mutex;

use crate::{
    App, account,
    audit::{self, Area, containing},
    auth::{self, Admin, User, hash_token},
    changes,
    config::Webhooks,
    db::{Conn, DAY_MS, Flag, now},
    error::{Error, Result},
    jobs::Job,
    transfer,
};

// People.

#[derive(Serialize, sqlx::FromRow)]
struct Account {
    id: String,
    email: String,
    name: String,
    #[sqlx(try_from = "i64")]
    is_admin: Flag,
    #[sqlx(try_from = "i64")]
    disabled: Flag,
    created_at: i64,
    #[sqlx(try_from = "i64")]
    has_sso: Flag,
    #[sqlx(try_from = "i64")]
    two_step: Flag,
    last_active_at: Option<i64>,
    /// When a demo account is deleted.
    demo_until: Option<i64>,
    /// Someone in the examples, who stays as long as the last demo account.
    #[sqlx(try_from = "i64")]
    is_example: Flag,
    /// Where they are signed in.
    sessions: i64,
    projects: i64,
    open_tasks: i64,
    /// In the last 30 days.
    completed: i64,
}

/// What to list, a page at a time, as there can be very many.
#[derive(Deserialize)]
pub struct Find {
    #[serde(default)]
    q: String,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    only: String,
    #[serde(default)]
    offset: i64,
    limit: Option<i64>,
}

const MAX_PAGE: i64 = 100;

pub async fn users(
    State(app): State<App>,
    _admin: Admin,
    Query(find): Query<Find>,
) -> Result<Json<Value>> {
    let month = now() - 30 * DAY_MS;
    // Counts are only made for everyone when they decide the order.
    let (join, order) = match find.sort.as_str() {
        "" | "active" => (
            String::new(),
            "COALESCE(u.last_active_at, 0) DESC, u.id DESC",
        ),
        // In order of creation.
        "joined" => (String::new(), "u.id DESC"),
        "name" => (String::new(), "lower(u.name), u.id"),
        "completed" => (
            format!(
                "LEFT JOIN (SELECT user_id, COUNT(*) AS amount FROM completions
                 WHERE completed_at > {month} GROUP BY user_id) c ON c.user_id = u.id"
            ),
            "COALESCE(c.amount, 0) DESC, u.id DESC",
        ),
        "tasks" => (
            "LEFT JOIN (SELECT m.user_id, COUNT(*) AS amount FROM project_members m
                 JOIN tasks t ON t.project_id = m.project_id
                 WHERE t.completed_at IS NULL GROUP BY m.user_id) c ON c.user_id = u.id"
                .to_owned(),
            "COALESCE(c.amount, 0) DESC, u.id DESC",
        ),
        _ => return Err(Error::bad("Unknown order")),
    };
    let only = match find.only.as_str() {
        "" => "1 = 1",
        "admins" => "u.is_admin = 1",
        "disabled" => "u.disabled = 1",
        "demo" => "u.demo_until IS NOT NULL",
        _ => return Err(Error::bad("Unknown filter")),
    };
    let matches = "($1 = '%%' OR lower(u.name) LIKE $1 ESCAPE '\\' OR u.email LIKE $1 ESCAPE '\\')";
    let pattern = containing(&find.q);
    let limit = find.limit.unwrap_or(50).clamp(1, MAX_PAGE);
    let mut tx = app.db.begin().await?;
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM users u WHERE {only} AND {matches}"
    )))
    .bind(&pattern)
    .fetch_one(&mut *tx)
    .await?;
    let ids: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT u.id FROM users u {join} WHERE {only} AND {matches}
         ORDER BY {order} LIMIT $2 OFFSET $3"
    )))
    .bind(&pattern)
    .bind(limit)
    .bind(find.offset.max(0))
    .fetch_all(&mut *tx)
    .await?;
    let users = accounts(&mut tx, &ids).await?;
    tx.commit().await?;
    Ok(Json(json!({
        "users": users,
        "total": total,
        "password_login": app.config.password_login,
        "demo": app.config.demo.is_some(),
        "admin_by_group": app.config.admin_by_group(),
    })))
}

pub async fn show_user(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let user = accounts(&mut conn, &[id]).await?.pop();
    Ok(Json(json!(user.ok_or_else(Error::not_found)?)))
}

/// These accounts, in the same order.
async fn accounts(conn: &mut Conn, ids: &[String]) -> Result<Vec<Account>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let places: Vec<_> = (0..ids.len()).map(|i| format!("${}", i + 3)).collect();
    let sql = format!(
        "SELECT u.id, u.email, u.name, u.is_admin, u.disabled, u.created_at,
             CASE WHEN u.oidc_subject IS NULL THEN CAST(0 AS BIGINT) ELSE CAST(1 AS BIGINT) END AS has_sso,
             CASE WHEN EXISTS (SELECT 1 FROM two_step x WHERE x.user_id = u.id AND x.enabled_at IS NOT NULL)
                 THEN CAST(1 AS BIGINT) ELSE CAST(0 AS BIGINT) END AS two_step,
             u.last_active_at, u.demo_until,
             CASE WHEN u.demo_until IS NOT NULL AND (u.email LIKE 'sam.example@%' OR u.email LIKE 'alex.example@%')
                 THEN CAST(1 AS BIGINT) ELSE CAST(0 AS BIGINT) END AS is_example,
             (SELECT COUNT(*) FROM sessions s WHERE s.user_id = u.id AND s.expires_at > $1) AS sessions,
             (SELECT COUNT(*) FROM project_members m JOIN projects p ON p.id = m.project_id
                WHERE m.user_id = u.id AND p.is_inbox = 0) AS projects,
             (SELECT COUNT(*) FROM project_members m JOIN tasks t ON t.project_id = m.project_id
                WHERE m.user_id = u.id AND t.completed_at IS NULL) AS open_tasks,
             (SELECT COUNT(*) FROM completions c
                WHERE c.user_id = u.id AND c.completed_at > $2) AS completed
         FROM users u WHERE u.id IN ({})",
        places.join(", ")
    );
    let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(now())
        .bind(now() - 30 * DAY_MS);
    for id in ids {
        query = query.bind(id);
    }
    let mut users: Vec<Account> = query.fetch_all(conn).await?;
    users.sort_by_key(|user| ids.iter().position(|id| *id == user.id));
    Ok(users)
}

/// What to call someone in the log. Fails when there is no such account.
pub async fn name_of(conn: &mut Conn, id: &str) -> Result<String> {
    let user: Option<(String, String)> =
        sqlx::query_as("SELECT name, email FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?;
    let (name, email) = user.ok_or_else(Error::not_found)?;
    Ok(format!("{name} ({email})"))
}

/// Refuse for accounts that nobody should keep or get into another way.
async fn require_normal(conn: &mut Conn, id: &str) -> Result<()> {
    let count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = $1 AND demo_until IS NULL")
            .bind(id)
            .fetch_one(conn)
            .await?;
    if count == 0 {
        return Err(Error::bad("Make this demo account a regular one first"));
    }
    Ok(())
}

/// Someone else may have changed your own access at the same time.
pub async fn still_admin(conn: &mut Conn, admin: &User) -> Result<()> {
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE id = $1 AND is_admin = 1 AND disabled = 0",
    )
    .bind(&admin.id)
    .fetch_one(conn)
    .await?;
    if count == 0 {
        return Err(Error::forbidden("Only administrators can do this"));
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct UpdateUser {
    is_admin: Option<bool>,
    disabled: Option<bool>,
}

pub async fn update_user(
    State(app): State<App>,
    admin: Admin,
    Path(id): Path<String>,
    Json(input): Json<UpdateUser>,
) -> Result<StatusCode> {
    // This also guarantees that there is always one administrator left.
    if id == admin.0.id {
        return Err(Error::bad("You can't change your own access"));
    }
    let mut tx = app.write().await?;
    still_admin(&mut tx, &admin.0).await?;
    let name = name_of(&mut tx, &id).await?;
    if let Some(is_admin) = input.is_admin {
        require_normal(&mut tx, &id).await?;
        let subject: Option<Option<String>> =
            sqlx::query_scalar("SELECT oidc_subject FROM users WHERE id = $1")
                .bind(&id)
                .fetch_optional(&mut *tx)
                .await?;
        if app.config.admin_by_group() && subject.flatten().is_some() {
            return Err(Error::bad(
                "Groups at the single sign-on provider decide who is administrator",
            ));
        }
        sqlx::query("UPDATE users SET is_admin = $1 WHERE id = $2")
            .bind(is_admin as i64)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        let action = if is_admin {
            "Made {} administrator"
        } else {
            "Removed {} as administrator"
        };
        audit::record(
            &mut tx,
            Area::Accounts,
            &admin.0.id,
            &action.replace("{}", &name),
        )
        .await?;
    }
    if let Some(disabled) = input.disabled {
        sqlx::query("UPDATE users SET disabled = $1 WHERE id = $2")
            .bind(disabled as i64)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM sessions WHERE user_id = $1")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
        let action = if disabled { "Disabled" } else { "Enabled" };
        audit::record(
            &mut tx,
            Area::Accounts,
            &admin.0.id,
            &format!("{action} the account of {name}"),
        )
        .await?;
    }
    tx.commit().await?;
    app.hub.notify([id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Create a link with which a user can choose a new password.
pub async fn reset_user(
    State(app): State<App>,
    admin: Admin,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    auth::require_password_login(&app)?;
    let mut tx = app.write().await?;
    let name = name_of(&mut tx, &id).await?;
    require_normal(&mut tx, &id).await?;
    let token = auth::create_reset(&mut tx, &id).await?;
    let action = format!("Created a password reset link for {name}");
    audit::record(&mut tx, Area::Accounts, &admin.0.id, &action).await?;
    tx.commit().await?;
    Ok(Json(json!({ "token": token })))
}

pub async fn sign_out_user(
    State(app): State<App>,
    admin: Admin,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let name = name_of(&mut tx, &id).await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Area::Accounts,
        &admin.0.id,
        &format!("Signed out {name}"),
    )
    .await?;
    tx.commit().await?;
    app.hub.notify([id]);
    Ok(StatusCode::NO_CONTENT)
}

/// End all sessions except this one.
pub async fn sign_out_everyone(
    State(app): State<App>,
    admin: Admin,
    headers: HeaderMap,
) -> Result<StatusCode> {
    let current = auth::cookie(&headers, "session").unwrap_or_default();
    let mut tx = app.write().await?;
    sqlx::query("DELETE FROM sessions WHERE token_hash <> $1")
        .bind(hash_token(&current))
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Area::Accounts,
        &admin.0.id,
        "Signed out everyone else",
    )
    .await?;
    tx.commit().await?;
    app.hub.notify_everyone();
    Ok(StatusCode::NO_CONTENT)
}

/// Delete an account that was disabled before, with everything that is only
/// theirs. Shared projects go on, with someone else as owner.
pub async fn delete_user(
    State(app): State<App>,
    admin: Admin,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    still_admin(&mut tx, &admin.0).await?;
    let name = name_of(&mut tx, &id).await?;
    let disabled: i64 = sqlx::query_scalar(
        "SELECT CASE WHEN demo_until IS NULL THEN disabled ELSE CAST(1 AS BIGINT) END
         FROM users WHERE id = $1",
    )
    .bind(&id)
    .fetch_one(&mut *tx)
    .await?;
    // Which can't be done to yourself either. Those for the demo go anyway.
    if disabled == 0 {
        return Err(Error::bad("Disable this account first"));
    }
    let others = crate::account::remove(&mut tx, &id).await?;
    let action = format!("Deleted the account of {name}");
    audit::record(&mut tx, Area::Accounts, &admin.0.id, &action).await?;
    tx.commit().await?;
    app.hub.notify(others);
    Ok(StatusCode::NO_CONTENT)
}

// Statistics.

/// Numbers that took long to compute, which are used again for a while. That
/// way they are of this moment on a small server, and don't get in the way on
/// a large one.
#[derive(Clone, Default)]
pub struct Cache(Arc<Mutex<HashMap<String, Cached>>>);

struct Cached {
    value: Value,
    at: i64,
    until: i64,
}

impl Cache {
    /// Also returns when it was computed. This does one at a time.
    async fn get(
        &self,
        key: String,
        compute: impl Future<Output = Result<Value>>,
    ) -> Result<(Value, i64)> {
        let mut cache = self.0.lock().await;
        let at = now();
        cache.retain(|_, cached| cached.until > at);
        if let Some(cached) = cache.get(&key) {
            return Ok((cached.value.clone(), cached.at));
        }
        let value = compute.await?;
        let took = now() - at;
        if took > 500 {
            let until = now() + (took * 60).min(30 * 60_000);
            let value = value.clone();
            cache.insert(key, Cached { value, at, until });
        }
        Ok((value, at))
    }
}

#[derive(Deserialize)]
pub struct Since {
    /// When the day started for the one who asks.
    today: i64,
}

pub async fn statistics(
    State(app): State<App>,
    _admin: Admin,
    Query(since): Query<Since>,
) -> Result<Json<Value>> {
    let key = format!("statistics {}", since.today);
    let compute = compute_statistics(&app, since.today);
    let (mut value, at) = app.cache.get(key, compute).await?;
    // For when it isn't of this moment.
    value["at"] = at.into();
    value["server"] = describe_server(&app).await?;
    Ok(Json(value))
}

async fn compute_statistics(app: &App, today: i64) -> Result<Value> {
    let mut tx = app.db.begin().await?;
    let mut counts = Map::new();
    let now = now();
    for (name, sql, at) in [
        (
            "users",
            "SELECT COUNT(*) FROM users WHERE disabled = 0 AND created_at < $1",
            i64::MAX,
        ),
        (
            "active_week",
            "SELECT COUNT(*) FROM users WHERE last_active_at > $1",
            now - 7 * DAY_MS,
        ),
        (
            "active_today",
            "SELECT COUNT(*) FROM users WHERE last_active_at >= $1",
            today,
        ),
        (
            "admins",
            "SELECT COUNT(*) FROM users WHERE is_admin = 1 AND disabled = 0 AND created_at < $1",
            i64::MAX,
        ),
        (
            "projects",
            "SELECT COUNT(*) FROM projects WHERE is_inbox = 0 AND archived = 0 AND created_at < $1",
            i64::MAX,
        ),
        (
            "shared",
            "SELECT COUNT(*) FROM (SELECT project_id FROM project_members
                GROUP BY project_id HAVING COUNT(*) > 1) shared
             JOIN projects p ON p.id = shared.project_id WHERE p.archived = 0 AND p.created_at < $1",
            i64::MAX,
        ),
        (
            "tasks",
            "SELECT COUNT(*) FROM tasks WHERE created_at < $1",
            i64::MAX,
        ),
        (
            "open",
            "SELECT COUNT(*) FROM tasks WHERE completed_at IS NULL AND created_at < $1",
            i64::MAX,
        ),
        (
            "added_today",
            "SELECT COUNT(*) FROM tasks WHERE created_at >= $1",
            today,
        ),
        (
            "completed_today",
            "SELECT COUNT(*) FROM completions WHERE completed_at >= $1",
            today,
        ),
        (
            "completed_week",
            "SELECT COUNT(*) FROM completions WHERE completed_at > $1",
            now - 7 * DAY_MS,
        ),
        (
            "completed",
            "SELECT COUNT(*) FROM completions WHERE completed_at < $1",
            i64::MAX,
        ),
        (
            "comments",
            "SELECT COUNT(*) FROM comments WHERE created_at < $1",
            i64::MAX,
        ),
        (
            "trash",
            "SELECT COUNT(*) FROM deleted_tasks WHERE deleted_at < $1",
            i64::MAX,
        ),
        (
            "guest_links",
            "SELECT COUNT(*) FROM guest_links WHERE enabled = 1 AND (expires_at IS NULL OR expires_at > $1)",
            now,
        ),
        (
            "api_keys",
            "SELECT COUNT(*) FROM api_keys WHERE expires_at IS NULL OR expires_at > $1",
            now,
        ),
        (
            "webhooks",
            "SELECT COUNT(*) FROM webhooks WHERE enabled = 1 AND created_at < $1",
            i64::MAX,
        ),
        (
            "broken_webhooks",
            "SELECT COUNT(*) FROM webhooks WHERE problem IS NOT NULL AND created_at < $1",
            i64::MAX,
        ),
        (
            "waiting_deliveries",
            "SELECT COUNT(*) FROM webhook_deliveries WHERE finished_at IS NULL AND created_at < $1",
            i64::MAX,
        ),
    ] {
        let count: i64 = sqlx::query_scalar(sql).bind(at).fetch_one(&mut *tx).await?;
        counts.insert(name.to_owned(), count.into());
    }
    tx.commit().await?;
    Ok(json!({ "counts": counts }))
}

/// How the server is set up and doing, always of this moment.
async fn describe_server(app: &App) -> Result<Value> {
    let config = &app.config;
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "started_at": app.started_at,
        "database": if config.database_url.starts_with("sqlite:") { "SQLite" } else { "PostgreSQL" },
        "database_bytes": app.database_bytes().await?,
        // What is left where the database and backups are.
        "disk": app.disk_space(),
        "public_url": config.public_url,
        "password_login": config.password_login,
        "sso": config.oidc.as_ref().map(|oidc| &oidc.name),
        "webhooks": app.options().webhooks != Webhooks::Off,
        "secret_key": crate::sync::secret_key(config),
        "mail": app.mail.health(),
    }))
}

#[derive(Deserialize)]
pub struct ActivityOf {
    #[serde(default)]
    user: String,
}

const SLOT_MS: i64 = 30 * 60 * 1000;

/// How much happened per half hour in the past year. The client adds these up
/// per day, because it knows the timezone.
pub async fn activity(
    State(app): State<App>,
    _admin: Admin,
    Query(of): Query<ActivityOf>,
) -> Result<Json<Value>> {
    let key = format!("activity {}", of.user);
    let (value, _) = app.cache.get(key, compute_activity(&app, of.user)).await?;
    Ok(Json(value))
}

async fn compute_activity(app: &App, user: String) -> Result<Value> {
    // Only when asked for, so that the indexes are of use.
    let only = if user.is_empty() {
        "$2 = ''"
    } else {
        "user_id = $2"
    };
    // Completions outlive tasks, so those are not taken from the activity.
    let sql = format!(
        "SELECT slot, kind, COUNT(*) AS amount FROM (
            SELECT completed_at / {SLOT_MS} AS slot, 'completed' AS kind FROM completions
            WHERE completed_at > $1 AND {only}
            UNION ALL
            SELECT at / {SLOT_MS}, CASE WHEN kind = 'added' THEN 'added' ELSE 'changed' END FROM activity
            WHERE at > $1 AND kind <> 'completed' AND {only}
         ) things GROUP BY slot, kind ORDER BY slot"
    );
    let rows: Vec<(i64, String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(now() - 380 * DAY_MS)
        .bind(user)
        .fetch_all(&app.db)
        .await?;
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(slot, kind, count)| json!([slot * SLOT_MS, kind, count]))
        .collect();
    Ok(json!(rows))
}

// Options and jobs.

pub async fn show_options(State(app): State<App>, _admin: Admin) -> Result<Json<Value>> {
    Ok(Json(app.describe_options().await?))
}

pub async fn change_options(
    State(app): State<App>,
    admin: Admin,
    Json(input): Json<Map<String, Value>>,
) -> Result<Json<Value>> {
    app.change_options(input, Some(&admin.0)).await?;
    Ok(Json(app.describe_options().await?))
}

pub async fn show_jobs(State(app): State<App>, _admin: Admin) -> Result<Json<Value>> {
    Ok(Json(app.describe_jobs().await?))
}

pub async fn run_job(
    State(app): State<App>,
    admin: Admin,
    Path(name): Path<String>,
) -> Result<StatusCode> {
    let job = Job::find(&name)?;
    let mut conn = app.db.acquire().await?;
    audit::record(
        &mut conn,
        Area::Server,
        &admin.0.id,
        &format!("Started {name}"),
    )
    .await?;
    drop(conn);
    app.start_job(job)?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn download_backup(
    State(app): State<App>,
    admin: Admin,
    Path(name): Path<String>,
) -> Result<impl IntoResponse> {
    let path = app.backup_path(&name)?;
    let file = match tokio::fs::File::open(&path).await {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::not_found());
        }
        file => file?,
    };
    // It has everything of everyone.
    let mut conn = app.db.acquire().await?;
    audit::record(
        &mut conn,
        Area::Data,
        &admin.0.id,
        &format!("Downloaded {name}"),
    )
    .await?;
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
        (
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        ),
    ];
    let body = Body::from_stream(tokio_util::io::ReaderStream::new(file));
    Ok((headers, body))
}

/// What someone should know before they restore a backup.
pub async fn preview_restore(
    State(app): State<App>,
    admin: Admin,
    Path(name): Path<String>,
) -> Result<Json<Value>> {
    let file = existing_backup(&app, &name)?;
    let unusable = |error: anyhow::Error| Error::bad(format!("This can't be restored: {error:#}"));
    let (accounts, tasks) = transfer::inspect(&file).await.map_err(unusable)?;
    let yours = (transfer::has_admin(&file, &admin.0.id).await).map_err(unusable)?;
    let (accounts_now, tasks_now) = transfer::count(&app.db).await?;
    Ok(Json(json!({
        "accounts": accounts,
        "tasks": tasks,
        "accounts_now": accounts_now,
        "tasks_now": tasks_now,
        // Whether they can still look after the server after this.
        "yours": yours,
        "needs_password": account::password_hash(&app, &admin.0).await?.is_some(),
    })))
}

/// Replace everything by what is in a backup, after saving what is there now.
pub async fn restore_backup(
    State(app): State<App>,
    admin: Admin,
    Path(name): Path<String>,
    Json(input): Json<account::Confirmation>,
) -> Result<Json<Value>> {
    account::confirm(&app, &admin.0, input).await?;
    let file = existing_backup(&app, &name)?;
    // Goes on when they close the page, which may be a proxy that stops waiting.
    let work = async move {
        let kept = app.put_back(&file).await.map_err(|error| {
            tracing::warn!("failed to restore {name}: {error:#}");
            Error::bad(format!("The backup isn't restored: {error:#}"))
        })?;
        let user = admin.0;
        tracing::info!("{} restored {name}", user.email);
        let mut conn = app.db.acquire().await?;
        // Their account may not be there anymore.
        let action = format!("Restored the backup {name}");
        audit::record_other(&mut conn, Area::Server, &user.name, &user.email, &action).await?;
        drop(conn);
        app.refresh_options().await?;
        let kept = kept.and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()));
        Ok(Json(json!({ "kept": kept })))
    };
    tokio::spawn(changes::keep_actor(work)).await?
}

fn existing_backup(app: &App, name: &str) -> Result<std::path::PathBuf> {
    let file = app.backup_path(name)?;
    if file.is_file() {
        Ok(file)
    } else {
        Err(Error::not_found())
    }
}
