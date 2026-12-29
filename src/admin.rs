//! What administrators can see and do: people, statistics, options and jobs.
//! They get to see how much there is, not what is in it.

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    App,
    auth::{self, Admin, User, hash_token},
    config::Webhooks,
    db::{Conn, DAY_MS, Flag, new_id, now},
    error::{Error, Result},
    jobs::Job,
};

/// Remember what an administrator did.
pub async fn log(conn: &mut Conn, by: Option<&User>, action: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO admin_log (id, at, user_id, user_name, action) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(new_id())
    .bind(now())
    .bind(by.map(|user| &user.id))
    .bind(by.map_or("Command line", |user| &user.name))
    .bind(action)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
struct LogEntry {
    id: String,
    at: i64,
    user_id: Option<String>,
    user_name: String,
    action: String,
}

pub async fn show_log(State(app): State<App>, _admin: Admin) -> Result<Json<Value>> {
    let entries: Vec<LogEntry> =
        sqlx::query_as("SELECT * FROM admin_log ORDER BY at DESC, id DESC LIMIT 200")
            .fetch_all(&app.db)
            .await?;
    Ok(Json(json!(entries)))
}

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
    last_active_at: Option<i64>,
    /// Where they are signed in.
    sessions: i64,
    projects: i64,
    open_tasks: i64,
    /// In the last 30 days.
    completed: i64,
}

pub async fn overview(State(app): State<App>, _admin: Admin) -> Result<Json<Value>> {
    let users: Vec<Account> = sqlx::query_as(
        "SELECT u.id, u.email, u.name, u.is_admin, u.disabled, u.created_at,
             CASE WHEN u.oidc_subject IS NULL THEN CAST(0 AS BIGINT) ELSE CAST(1 AS BIGINT) END AS has_sso,
             u.last_active_at,
             (SELECT COUNT(*) FROM sessions s WHERE s.user_id = u.id AND s.expires_at > $1) AS sessions,
             (SELECT COUNT(*) FROM projects p WHERE p.owner_id = u.id AND p.is_inbox = 0) AS projects,
             (SELECT COUNT(*) FROM tasks t JOIN projects p ON p.id = t.project_id
                WHERE p.owner_id = u.id AND t.completed_at IS NULL) AS open_tasks,
             (SELECT COUNT(*) FROM completions c
                WHERE c.user_id = u.id AND c.completed_at > $2) AS completed
         FROM users u ORDER BY u.created_at, u.id",
    )
    .bind(now())
    .bind(now() - 30 * DAY_MS)
    .fetch_all(&app.db)
    .await?;
    Ok(Json(json!({
        "users": users,
        "password_login": app.config.password_login,
        "admin_by_group": app.config.admin_by_group(),
    })))
}

/// What to call someone in the log. Fails when there is no such account.
async fn name_of(conn: &mut Conn, id: &str) -> Result<String> {
    let user: Option<(String, String)> =
        sqlx::query_as("SELECT name, email FROM users WHERE id = $1")
            .bind(id)
            .fetch_optional(conn)
            .await?;
    let (name, email) = user.ok_or_else(Error::not_found)?;
    Ok(format!("{name} ({email})"))
}

/// Someone else may have changed your own access at the same time.
async fn still_admin(conn: &mut Conn, admin: &User) -> Result<()> {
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
        log(&mut tx, Some(&admin.0), &action.replace("{}", &name)).await?;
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
        log(
            &mut tx,
            Some(&admin.0),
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
    let token = auth::create_reset(&mut tx, &id).await?;
    let action = format!("Created a password reset link for {name}");
    log(&mut tx, Some(&admin.0), &action).await?;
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
    log(&mut tx, Some(&admin.0), &format!("Signed out {name}")).await?;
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
    let users: Vec<String> =
        sqlx::query_scalar("DELETE FROM sessions WHERE token_hash <> $1 RETURNING user_id")
            .bind(hash_token(&current))
            .fetch_all(&mut *tx)
            .await?;
    log(&mut tx, Some(&admin.0), "Signed out everyone else").await?;
    tx.commit().await?;
    app.hub.notify(users);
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
    let disabled: i64 = sqlx::query_scalar("SELECT disabled FROM users WHERE id = $1")
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;
    // Which can't be done to yourself either.
    if disabled == 0 {
        return Err(Error::bad("Disable this account first"));
    }
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT o.user_id FROM project_members m
         JOIN project_members o ON o.project_id = m.project_id
         WHERE m.user_id = $1 AND o.user_id <> $1",
    )
    .bind(&id)
    .fetch_all(&mut *tx)
    .await?;
    // The member with the oldest account, as IDs are in order of creation.
    const NEXT: &str = "(SELECT MIN(m.user_id) FROM project_members m
         JOIN users u ON u.id = m.user_id AND u.disabled = 0
         WHERE m.project_id = projects.id AND m.user_id <> $1)";
    let sql = format!(
        "UPDATE projects SET owner_id = {NEXT}
         WHERE owner_id = $1 AND is_inbox = 0 AND {NEXT} IS NOT NULL"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    let action = format!("Deleted the account of {name}");
    log(&mut tx, Some(&admin.0), &action).await?;
    tx.commit().await?;
    app.hub.notify(others);
    Ok(StatusCode::NO_CONTENT)
}

// Statistics.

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
            since.today,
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
            "SELECT COUNT(*) FROM projects WHERE archived = 0 AND created_at < $1
            AND (SELECT COUNT(*) FROM project_members m WHERE m.project_id = projects.id) > 1",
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
            since.today,
        ),
        (
            "completed_today",
            "SELECT COUNT(*) FROM completions WHERE completed_at >= $1",
            since.today,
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
    let config = &app.config;
    Ok(Json(json!({
        "counts": counts,
        "server": {
            "version": env!("CARGO_PKG_VERSION"),
            "started_at": app.started_at,
            "database": if config.database_url.starts_with("sqlite:") { "SQLite" } else { "PostgreSQL" },
            "database_bytes": app.database_bytes().await?,
            "public_url": config.public_url,
            "password_login": config.password_login,
            "sso": config.oidc.as_ref().map(|oidc| &oidc.name),
            "webhooks": app.options().webhooks != Webhooks::Off,
        },
    })))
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
    // Completions outlive tasks, so those are not taken from the activity.
    let sql = format!(
        "SELECT slot, kind, COUNT(*) AS amount FROM (
            SELECT completed_at / {SLOT_MS} AS slot, 'completed' AS kind FROM completions
            WHERE completed_at > $1 AND ($2 = '' OR user_id = $2)
            UNION ALL
            SELECT at / {SLOT_MS}, CASE WHEN kind = 'added' THEN 'added' ELSE 'changed' END FROM activity
            WHERE at > $1 AND kind <> 'completed' AND ($2 = '' OR user_id = $2)
         ) things GROUP BY slot, kind ORDER BY slot"
    );
    let rows: Vec<(i64, String, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(now() - 380 * DAY_MS)
        .bind(of.user)
        .fetch_all(&app.db)
        .await?;
    let rows: Vec<_> = rows
        .into_iter()
        .map(|(slot, kind, count)| json!([slot * SLOT_MS, kind, count]))
        .collect();
    Ok(Json(json!(rows)))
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
    log(&mut conn, Some(&admin.0), &format!("Started {name}")).await?;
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
    log(&mut conn, Some(&admin.0), &format!("Downloaded {name}")).await?;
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
