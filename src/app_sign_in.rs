//! Signing in to an app. That happens in the browser, so that every way to sign
//! in works. The browser then gives the app a code, which the app exchanges for
//! a session of its own.
//!
//! Another app could intercept the code, so it only works together with a secret
//! that the app made up before, like PKCE does for OAuth (RFC 7636).

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    App,
    audit::{self, Area},
    auth::{self, User, hash_token, random_token},
    db::now,
    error::{Error, Result},
    sessions,
};

/// Long enough for a slow phone, as the app uses it right away.
const CODE_MS: i64 = 2 * 60 * 1000;
/// What a SHA-256 hash is as Base64.
const CHALLENGE_LENGTH: usize = 43;

#[derive(Deserialize)]
pub struct Allow {
    challenge: String,
}

/// Someone allows an app to use their account.
pub async fn allow(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
    Json(input): Json<Allow>,
) -> Result<Json<Value>> {
    let bytes = BASE64_URL_SAFE_NO_PAD.decode(&input.challenge);
    if input.challenge.len() != CHALLENGE_LENGTH || bytes.is_err() {
        return Err(Error::bad("Start signing in from the app again"));
    }
    let code = random_token();
    let mut tx = app.write().await?;
    sqlx::query("DELETE FROM app_codes WHERE expires_at < $1 OR user_id = $2")
        .bind(now())
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO app_codes (code_hash, user_id, session_hash, challenge, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(hash_token(&code))
    .bind(&user.id)
    .bind(sessions::current(&headers))
    .bind(&input.challenge)
    .bind(now() + CODE_MS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(json!({ "code": code })))
}

#[derive(Deserialize)]
pub struct Exchange {
    code: String,
    /// What the challenge is the hash of.
    verifier: String,
}

/// The app starts its session.
pub async fn exchange(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Exchange>,
) -> Result<Response> {
    let refused = || Error::bad("Signing in took too long, please try again");
    let mut tx = app.write().await?;
    // Works once, also when the rest is wrong.
    let found: Option<(String, String)> = sqlx::query_as(
        "DELETE FROM app_codes WHERE code_hash = $1 AND expires_at > $2 RETURNING user_id, challenge",
    )
    .bind(hash_token(&input.code))
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?;
    let (user_id, challenge) = found.ok_or_else(refused)?;
    let matches = BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&input.verifier)) == challenge;
    if !matches || User::find(&mut tx, &user_id).await?.is_none() {
        tx.commit().await?;
        return Err(refused());
    }
    let cookie = auth::start_session(&app, &mut tx, &headers, &user_id).await?;
    audit::record(&mut tx, Area::SignIn, &user_id, "Signed in to the app").await?;
    tx.commit().await?;
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response())
}
