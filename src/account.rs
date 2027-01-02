//! Deleting an account, by its owner or by an administrator.

use axum::{
    Json,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{User, set_cookie},
    db::Conn,
    error::{Error, Result},
};

/// Who a shared project of $1 goes to: the member with the oldest account, as
/// IDs are in order of creation. Nobody gets those of a demo
/// account, which end along with it.
const NEXT: &str = "(SELECT MIN(m.user_id) FROM project_members m
     JOIN users u ON u.id = m.user_id AND u.disabled = 0
     WHERE m.project_id = projects.id AND m.user_id <> $1
         AND (SELECT demo_until FROM users WHERE id = $1) IS NULL)";

/// Delete an account with everything that is only theirs. Shared projects go on,
/// with someone else as owner. Returns who was in those.
pub async fn remove(conn: &mut Conn, id: &str) -> Result<Vec<String>> {
    let others: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT o.user_id FROM project_members m
         JOIN project_members o ON o.project_id = m.project_id
         WHERE m.user_id = $1 AND o.user_id <> $1",
    )
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    let projects: Vec<String> =
        sqlx::query_scalar("SELECT project_id FROM project_members WHERE user_id = $1")
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
    for project in &projects {
        crate::turns::leave(&mut *conn, project, id).await?;
    }
    let sql = format!(
        "UPDATE projects SET owner_id = {NEXT}, editing = NULL, passed_on = 1
         WHERE owner_id = $1 AND is_inbox = 0 AND {NEXT} IS NOT NULL"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(id)
        .execute(conn)
        .await?;
    Ok(others)
}

/// Whether nobody would be left to look after the server. That includes the
/// only account, as whoever opens the server next would become administrator.
async fn is_last_admin(conn: &mut Conn, id: &str) -> Result<bool> {
    let (own, others): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(CASE WHEN id = $1 THEN 1 END), COUNT(CASE WHEN id <> $1 THEN 1 END)
         FROM users WHERE is_admin = 1 AND disabled = 0",
    )
    .bind(id)
    .fetch_one(conn)
    .await?;
    Ok(own > 0 && others == 0)
}

pub async fn password_hash(app: &App, user: &User) -> Result<Option<String>> {
    // Someone who can't sign in with it may not know it anymore.
    if !app.config.password_login {
        return Ok(None);
    }
    Ok(
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(&user.id)
            .fetch_one(&app.db)
            .await?,
    )
}

/// What happens when someone deletes their account.
pub async fn preview(State(app): State<App>, user: User) -> Result<Json<Value>> {
    let needs_password = password_hash(&app, &user).await?.is_some();
    let mut tx = app.db.begin().await?;
    let sql = format!(
        "SELECT name, (SELECT u.name FROM users u WHERE u.id = {NEXT}) AS next_owner,
             (SELECT COUNT(*) FROM tasks t WHERE t.project_id = projects.id
                 AND t.completed_at IS NULL) AS open_tasks
         FROM projects WHERE owner_id = $1 ORDER BY lower(name), id"
    );
    let projects: Vec<(String, Option<String>, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(&user.id)
        .fetch_all(&mut *tx)
        .await?;
    let last_admin = is_last_admin(&mut tx, &user.id).await?;
    tx.commit().await?;
    let gone: Vec<_> = projects
        .iter()
        .filter(|(_, next, _)| next.is_none())
        .collect();
    let passed_on: Vec<_> = projects
        .iter()
        .filter_map(|(name, next, _)| Some(json!({ "name": name, "to": next.as_ref()? })))
        .collect();
    Ok(Json(json!({
        "last_admin": last_admin,
        "needs_password": needs_password,
        // Without the inbox, which everyone has.
        "projects": gone.len().saturating_sub(1),
        "open_tasks": gone.iter().map(|(_, _, tasks)| tasks).sum::<i64>(),
        "passed_on": passed_on,
    })))
}

#[derive(Deserialize)]
pub struct Confirmation {
    #[serde(default)]
    password: String,
    /// For those without a password.
    #[serde(default)]
    email: String,
}

/// Before something that can't be undone easily, as others can find a device that
/// is signed in.
pub async fn confirm(app: &App, user: &User, input: Confirmation) -> Result<()> {
    let hash = password_hash(app, user).await?;
    if hash.is_some() {
        if !(app.passwords.verify_own(user, input.password, hash)).await? {
            return Err(Error::bad("Your current password is wrong"));
        }
    } else if input.email.trim().to_lowercase() != user.email {
        return Err(Error::bad("This isn't the email address of your account"));
    }
    Ok(())
}

/// Delete your own account.
pub async fn delete(
    State(app): State<App>,
    user: User,
    Json(input): Json<Confirmation>,
) -> Result<Response> {
    confirm(&app, &user, input).await?;
    let mut tx = app.write().await?;
    if is_last_admin(&mut tx, &user.id).await? {
        return Err(Error::bad(
            "You are the only administrator. Make someone else administrator first.",
        ));
    }
    let action = "Deleted their own account";
    audit::record(&mut tx, Area::Accounts, &user.id, action).await?;
    let mut others = remove(&mut tx, &user.id).await?;
    tx.commit().await?;
    // Their other devices find out that they are signed out.
    others.push(user.id);
    app.hub.notify(others);
    let cookie = set_cookie(&app, "session", "", 0);
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}
