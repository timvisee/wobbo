//! Lets users see where they are signed in, and end those sessions.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde::Serialize;

use crate::{
    App,
    auth::{User, cookie, hash_token},
    db::now,
    error::Result,
};

#[derive(Serialize, sqlx::FromRow)]
pub struct Session {
    /// The hash of the token, which is of no use to sign in with.
    #[sqlx(rename = "token_hash")]
    id: String,
    user_agent: String,
    created_at: i64,
    last_used_at: i64,
    /// Whether this is the session that asks.
    #[sqlx(skip)]
    current: bool,
}

fn current(headers: &HeaderMap) -> String {
    hash_token(&cookie(headers, "session").unwrap_or_default())
}

pub async fn list(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
) -> Result<Json<Vec<Session>>> {
    let mut sessions: Vec<Session> = sqlx::query_as(
        "SELECT token_hash, user_agent, created_at, last_used_at FROM sessions
         WHERE user_id = $1 AND expires_at > $2 ORDER BY last_used_at DESC, token_hash",
    )
    .bind(&user.id)
    .bind(now())
    .fetch_all(&app.db)
    .await?;
    let current = current(&headers);
    for session in &mut sessions {
        session.current = session.id == current;
    }
    sessions.sort_by_key(|session| !session.current);
    Ok(Json(sessions))
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = $1 AND user_id = $2")
        .bind(id)
        .bind(&user.id)
        .execute(&app.db)
        .await?;
    // Makes the other device notice right away.
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// End all sessions except this one.
pub async fn delete_others(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
) -> Result<StatusCode> {
    sqlx::query("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> $2")
        .bind(&user.id)
        .bind(current(&headers))
        .execute(&app.db)
        .await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}
