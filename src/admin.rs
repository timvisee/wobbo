//! User management for administrators.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    auth::{self, Admin},
    db::Flag,
    error::{Error, Result},
};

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
}

pub async fn overview(State(app): State<App>, _admin: Admin) -> Result<Json<Value>> {
    let users: Vec<Account> = sqlx::query_as(
        "SELECT id, email, name, is_admin, disabled, created_at,
             CASE WHEN oidc_subject IS NULL THEN CAST(0 AS BIGINT) ELSE CAST(1 AS BIGINT) END AS has_sso
         FROM users ORDER BY created_at",
    )
    .fetch_all(&app.db)
    .await?;
    Ok(Json(json!({
        "users": users,
        "password_login": app.config.password_login,
        "admin_by_group": app.config.admin_by_group(),
    })))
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
    // Someone else may have changed your own access at the same time.
    let still_admin: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE id = $1 AND is_admin = 1 AND disabled = 0",
    )
    .bind(&admin.0.id)
    .fetch_one(&mut *tx)
    .await?;
    if still_admin == 0 {
        return Err(Error::forbidden("Only administrators can do this"));
    }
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
    }
    tx.commit().await?;
    app.hub.notify([id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Create a link with which a user can choose a new password.
pub async fn reset_user(
    State(app): State<App>,
    _admin: Admin,
    Path(id): Path<String>,
) -> Result<Json<Value>> {
    auth::require_password_login(&app)?;
    let mut conn = app.db.acquire().await?;
    let exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = $1")
        .bind(&id)
        .fetch_one(&mut *conn)
        .await?;
    if exists == 0 {
        return Err(Error::not_found());
    }
    let token = auth::create_reset(&mut conn, &id).await?;
    Ok(Json(json!({ "token": token })))
}
