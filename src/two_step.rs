//! Two-step sign-in: after the password comes a code from an authenticator app
//! (TOTP, RFC 6238) or a backup code. Only for signing in with a password, as a
//! provider for single sign-on has its own ways.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use hmac::{Hmac, KeyInit, Mac};
use serde::Deserialize;
use serde_json::{Value, json};
use sha1::Sha1;

use crate::{
    App,
    admin::name_of,
    audit::{self, Area},
    auth::{Admin, User, hash_token},
    db::{Conn, now},
    error::{Error, Result},
    oidc::confirm,
};

const PERIOD_MS: i64 = 30_000;
const BACKUP_CODES: usize = 10;
/// The most wrong codes that someone gets before having to wait.
const MAX_WRONG: u32 = 5;
/// As authenticator apps expect it.
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
/// For backup codes, without letters that look like something else.
pub const READABLE: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

pub fn random_text(alphabet: &[u8; 32], length: usize) -> String {
    let mut bytes = vec![0; length];
    getrandom::fill(&mut bytes).expect("system randomness is available");
    let pick = |byte: &u8| char::from(alphabet[usize::from(byte % 32)]);
    bytes.iter().map(pick).collect()
}

fn decode(secret: &str) -> Vec<u8> {
    let (mut bytes, mut buffer, mut bits) = (vec![], 0_u32, 0);
    for char in secret.bytes() {
        let value = BASE32.iter().position(|other| *other == char).unwrap_or(0);
        buffer = (buffer << 5 | value as u32) & 0xfff;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            bytes.push((buffer >> bits) as u8);
        }
    }
    bytes
}

/// The code for a period of half a minute.
fn code_at(secret: &str, step: i64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(&decode(secret)).expect("any length is fine");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let at = usize::from(hash[19] & 15);
    let number = u32::from_be_bytes([hash[at], hash[at + 1], hash[at + 2], hash[at + 3]]);
    format!("{:06}", (number & 0x7fff_ffff) % 1_000_000)
}

/// Which period a code is for. Clocks may differ a little.
fn step_of(secret: &str, code: &str) -> Option<i64> {
    let current = now() / PERIOD_MS;
    (current - 1..=current + 1).find(|step| code_at(secret, *step) == code)
}

/// Without what people and apps put in between.
fn clean(code: &str) -> String {
    let letters = code.chars().filter(|c| !c.is_whitespace() && *c != '-');
    letters.take(40).collect::<String>().to_lowercase()
}

fn hash_backup(user_id: &str, code: &str) -> String {
    let code: String = code
        .chars()
        .map(|c| match c {
            'o' => '0',
            'i' | 'l' => '1',
            c => c,
        })
        .collect();
    hash_token(&format!("{user_id} {code}"))
}

/// Replace the backup codes. They are only readable now.
async fn new_codes(conn: &mut Conn, user_id: &str) -> Result<Vec<String>> {
    sqlx::query("DELETE FROM backup_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    let mut codes = vec![];
    for _ in 0..BACKUP_CODES {
        let code = random_text(READABLE, 10);
        sqlx::query("INSERT INTO backup_codes (code_hash, user_id) VALUES ($1, $2)")
            .bind(hash_backup(user_id, &code))
            .bind(user_id)
            .execute(&mut *conn)
            .await?;
        codes.push(format!("{}-{}", &code[..5], &code[5..]));
    }
    Ok(codes)
}

async fn count_codes(conn: &mut Conn, user_id: &str) -> Result<i64> {
    let count = sqlx::query_scalar("SELECT COUNT(*) FROM backup_codes WHERE user_id = $1");
    Ok(count.bind(user_id).fetch_one(conn).await?)
}

/// The secret, when this is in use.
async fn secret_of(conn: &mut Conn, user_id: &str) -> Result<Option<String>> {
    let secret = sqlx::query_scalar(
        "SELECT secret FROM two_step WHERE user_id = $1 AND enabled_at IS NOT NULL",
    );
    Ok(secret.bind(user_id).fetch_optional(conn).await?)
}

pub async fn is_on(app: &App, user_id: &str) -> Result<bool> {
    let mut conn = app.db.acquire().await?;
    Ok(secret_of(&mut conn, user_id).await?.is_some())
}

/// How someone got past the second step.
pub enum Passed {
    /// They don't use it, or used their app.
    Normally,
    /// How many are left.
    WithBackupCode(i64),
    /// They didn't give a code yet.
    NeedsCode,
}

/// Check a code for whoever proved who they are otherwise, and use it up.
pub async fn check(app: &App, user_id: &str, code: Option<&str>) -> Result<Passed> {
    if !is_on(app, user_id).await? {
        return Ok(Passed::Normally);
    }
    let code = clean(code.unwrap_or_default());
    if code.is_empty() {
        return Ok(Passed::NeedsCode);
    }
    let max = app.passwords.allowed(1).min(MAX_WRONG);
    let limit = [(format!("code {user_id}"), max)];
    app.passwords.attempt(&limit)?;
    let mut tx = app.write().await?;
    // Turned off in the meantime.
    let Some(secret) = secret_of(&mut tx, user_id).await? else {
        return Ok(Passed::Normally);
    };
    let (used, passed) = if code.len() == 6 {
        let used = match step_of(&secret, &code) {
            Some(step) => sqlx::query(
                "UPDATE two_step SET last_step = $1 WHERE user_id = $2 AND last_step < $1",
            )
            .bind(step)
            .bind(user_id)
            .execute(&mut *tx)
            .await?
            .rows_affected(),
            None => 0,
        };
        (used, Passed::Normally)
    } else {
        let used = sqlx::query("DELETE FROM backup_codes WHERE code_hash = $1 AND user_id = $2")
            .bind(hash_backup(user_id, &code))
            .bind(user_id)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        let left = count_codes(&mut tx, user_id).await?;
        if used > 0 {
            let action = format!("Used a backup code, {left} left");
            audit::record(&mut tx, Area::SignIn, user_id, &action).await?;
        }
        (used, Passed::WithBackupCode(left))
    };
    if used == 0 {
        audit::record(&mut tx, Area::SignIn, user_id, "Entered a wrong code").await?;
        tx.commit().await?;
        return Err(Error::bad(
            "This code is wrong or was used already. Wait for the next one, and check the clock of your phone",
        ));
    }
    tx.commit().await?;
    app.passwords.succeed(&limit);
    Ok(passed)
}

/// Whether it's on, and how many backup codes are left.
pub async fn show(State(app): State<App>, user: User) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let left = count_codes(&mut conn, &user.id).await?;
    Ok(Json(
        json!({ "enabled": user.two_step, "codes_left": left }),
    ))
}

#[derive(Deserialize)]
pub struct Start {
    password: String,
}

/// Begin setting it up. Nothing changes for signing in until it's finished.
pub async fn start(
    State(app): State<App>,
    user: User,
    Json(input): Json<Start>,
) -> Result<Json<Value>> {
    if !user.has_password.0 || !app.config.password_login {
        return Err(Error::bad("This is only for signing in with a password"));
    }
    confirm(&app, &user, input.password).await?;
    let mut tx = app.write().await?;
    if secret_of(&mut tx, &user.id).await?.is_some() {
        return Err(Error::bad("Two-step sign-in is on already"));
    }
    let secret = random_text(BASE32, 32);
    sqlx::query(
        "INSERT INTO two_step (user_id, secret, last_step) VALUES ($1, $2, 0)
         ON CONFLICT (user_id) DO UPDATE SET secret = excluded.secret, last_step = 0",
    )
    .bind(&user.id)
    .bind(&secret)
    .execute(&mut *tx)
    .await?;
    let codes = new_codes(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(Json(json!({ "secret": secret, "codes": codes })))
}

#[derive(Deserialize)]
pub struct Finish {
    code: String,
}

/// Turn it on, with a code that shows that the app works.
pub async fn finish(
    State(app): State<App>,
    user: User,
    Json(input): Json<Finish>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let secret: Option<String> =
        sqlx::query_scalar("SELECT secret FROM two_step WHERE user_id = $1 AND enabled_at IS NULL")
            .bind(&user.id)
            .fetch_optional(&mut *tx)
            .await?;
    let secret = secret.ok_or_else(|| Error::bad("Start again, this was set up elsewhere"))?;
    let step = step_of(&secret, &clean(&input.code)).ok_or_else(|| {
        Error::bad("This code is wrong. Try the next one, and check the clock of your phone")
    })?;
    sqlx::query("UPDATE two_step SET enabled_at = $1, last_step = $2 WHERE user_id = $3")
        .bind(now())
        .bind(step)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    let action = "Turned on two-step sign-in";
    audit::record(&mut tx, Area::Accounts, &user.id, action).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Confirm {
    password: String,
    code: String,
}

/// Whoever finds a signed in device can't turn this off or get codes.
async fn confirm_both(app: &App, user: &User, input: Confirm) -> Result<()> {
    if !user.two_step.0 {
        return Err(Error::bad("Two-step sign-in is off"));
    }
    confirm(app, user, input.password).await?;
    match check(app, &user.id, Some(&input.code)).await? {
        Passed::NeedsCode => Err(Error::bad("Enter a code too")),
        _ => Ok(()),
    }
}

/// Replace all backup codes.
pub async fn renew_codes(
    State(app): State<App>,
    user: User,
    Json(input): Json<Confirm>,
) -> Result<Json<Value>> {
    confirm_both(&app, &user, input).await?;
    let mut tx = app.write().await?;
    let codes = new_codes(&mut tx, &user.id).await?;
    let action = "Created new backup codes";
    audit::record(&mut tx, Area::Accounts, &user.id, action).await?;
    tx.commit().await?;
    Ok(Json(json!({ "codes": codes })))
}

pub async fn turn_off(
    State(app): State<App>,
    user: User,
    Json(input): Json<Confirm>,
) -> Result<StatusCode> {
    confirm_both(&app, &user, input).await?;
    let mut tx = app.write().await?;
    clear(&mut tx, &user.id).await?;
    let action = "Turned off two-step sign-in";
    audit::record(&mut tx, Area::Accounts, &user.id, action).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Forget everything about it. Answers whether it was on.
pub async fn clear(conn: &mut Conn, user_id: &str) -> Result<bool> {
    let was_on = secret_of(conn, user_id).await?.is_some();
    sqlx::query("DELETE FROM backup_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM two_step WHERE user_id = $1")
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(was_on)
}

/// For someone who lost their phone and backup codes.
pub async fn clear_for(
    State(app): State<App>,
    admin: Admin,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    if id == admin.0.id {
        return Err(Error::bad("Turn this off in your own settings"));
    }
    let mut tx = app.write().await?;
    let name = name_of(&mut tx, &id).await?;
    if clear(&mut tx, &id).await? {
        let action = format!("Turned off two-step sign-in for {name}");
        audit::record(&mut tx, Area::Accounts, &admin.0.id, &action).await?;
    }
    tx.commit().await?;
    app.hub.notify([id]);
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_like_those_of_other_apps() {
        // The secret and times of RFC 6238, with the last six digits.
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(decode(secret), b"12345678901234567890");
        for (seconds, code) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code_at(secret, seconds / 30), code);
        }
    }

    #[test]
    fn backup_codes_can_be_typed_sloppily() {
        assert_eq!(clean(" ABCDE-12 345\n"), "abcde12345");
        assert_eq!(hash_backup("a", "olive"), hash_backup("a", "011ve"));
        assert_ne!(hash_backup("a", "x"), hash_backup("b", "x"));
    }
}
