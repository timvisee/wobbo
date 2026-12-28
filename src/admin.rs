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
    db::{Flag, now},
    error::{Error, Result},
    invites::Invite,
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
}

pub async fn overview(State(app): State<App>, _admin: Admin) -> Result<Json<Value>> {
    let users: Vec<Account> = sqlx::query_as(
        "SELECT id, email, name, is_admin, disabled, created_at FROM users ORDER BY created_at",
    )
    .fetch_all(&app.db)
    .await?;
    let invites: Vec<Invite> = sqlx::query_as(
        "SELECT * FROM invites WHERE project_id IS NULL AND expires_at > $1 ORDER BY expires_at",
    )
    .bind(now())
    .fetch_all(&app.db)
    .await?;
    Ok(Json(json!({ "users": users, "invites": invites })))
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
    let mut tx = app.db.begin().await?;
    if let Some(is_admin) = input.is_admin {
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
