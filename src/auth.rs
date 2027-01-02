//! Accounts, passwords and sessions.

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    Json,
    extract::{ConnectInfo, FromRequestParts, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::{
    App,
    audit::{self, Area},
    confirm,
    db::{Conn, DAY_MS, Flag, new_id, now},
    error::{Error, Result},
    invites, notices, oidc,
    options::Current,
    password,
    two_step::{self, Passed},
};

const MINUTE_MS: i64 = 60 * 1000;
const HOUR_MS: i64 = 60 * MINUTE_MS;
/// Accounts that someone can create in an hour when that is open to everyone.
const MAX_SIGNUPS: u32 = 20;

/// The signed in user. Use as a handler argument to require authentication.
#[derive(Clone, Debug, Serialize, sqlx::FromRow)]
pub struct User {
    pub id: String,
    pub email: String,
    pub name: String,
    #[sqlx(try_from = "i64")]
    pub is_admin: Flag,
    #[sqlx(try_from = "i64")]
    pub has_password: Flag,
    #[sqlx(try_from = "i64")]
    pub has_sso: Flag,
    /// Whether signing in with the password takes a code too.
    #[sqlx(try_from = "i64")]
    pub two_step: Flag,
    /// Whether there is a calendar feed.
    #[sqlx(try_from = "i64")]
    pub has_calendar: Flag,
    /// Tells the app who is new, to help them get started.
    pub created_at: i64,
    /// When a demo account is deleted. Nothing for others.
    pub demo_until: Option<i64>,
    #[sqlx(try_from = "String")]
    pub settings: Settings,
}

/// Preferences, stored as JSON text.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(transparent)]
pub struct Settings(serde_json::Map<String, serde_json::Value>);

impl From<String> for Settings {
    fn from(text: String) -> Self {
        Self(serde_json::from_str(&text).unwrap_or_default())
    }
}

impl Settings {
    /// The current time for the user, as far as the app told us their timezone.
    pub fn now(&self) -> chrono::NaiveDateTime {
        self.local(chrono::Utc::now())
    }

    /// What the clock of the user says at some moment.
    pub fn local(&self, at: chrono::DateTime<chrono::Utc>) -> chrono::NaiveDateTime {
        let name = self.0.get("timezone").and_then(|name| name.as_str());
        let zone = name.and_then(|name| name.parse().ok());
        let zone: chrono_tz::Tz = zone.unwrap_or(chrono_tz::UTC);
        at.with_timezone(&zone).naive_local()
    }

    /// Whether something is on, or nothing if the user didn't choose.
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.0.get(name)?.as_bool()
    }

    /// Whether someone uses a feature. For who didn't choose, everything that the
    /// server has to know about is on, like in web/src/lib/features.ts.
    pub fn has(&self, feature: &str) -> bool {
        self.flag(&format!("feature_{feature}")).unwrap_or(true)
    }

    pub fn number(&self, name: &str) -> Option<i64> {
        self.0.get(name)?.as_i64()
    }

    pub fn get(&self, name: &str) -> Option<&serde_json::Value> {
        self.0.get(name)
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.as_str()
    }
}

const SELECT_USER: &str = "SELECT u.id, u.email, u.name, u.is_admin, u.settings, u.created_at, u.demo_until,
        CASE WHEN u.password_hash IS NULL THEN CAST(0 AS BIGINT) ELSE CAST(1 AS BIGINT) END AS has_password,
        CASE WHEN u.oidc_subject IS NULL THEN CAST(0 AS BIGINT) ELSE CAST(1 AS BIGINT) END AS has_sso,
        CASE WHEN EXISTS (SELECT 1 FROM two_step x WHERE x.user_id = u.id AND x.enabled_at IS NOT NULL)
            THEN CAST(1 AS BIGINT) ELSE CAST(0 AS BIGINT) END AS two_step,
        CASE WHEN u.calendar_token_hash IS NULL THEN CAST(0 AS BIGINT) ELSE CAST(1 AS BIGINT) END AS has_calendar
     FROM users u";

impl User {
    /// Load a user, unless the account is disabled or its demo ended.
    pub async fn find(conn: &mut Conn, id: &str) -> Result<Option<Self>> {
        let sql = format!(
            "{SELECT_USER} WHERE u.id = $1 AND u.disabled = 0
             AND (u.demo_until IS NULL OR u.demo_until > $2)"
        );
        Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .bind(now())
            .fetch_optional(conn)
            .await?)
    }
}

impl FromRequestParts<App> for User {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let expired = || Error::unauthorized("Please sign in");
        let token = cookie(&parts.headers, "session").ok_or_else(expired)?;
        let hash = hash_token(&token);
        let user: Self = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "{SELECT_USER} JOIN sessions s ON s.user_id = u.id
             WHERE s.token_hash = $1 AND s.expires_at > $2 AND u.disabled = 0
             AND (u.demo_until IS NULL OR u.demo_until > $2)"
        )))
        .bind(&hash)
        .bind(now())
        .fetch_optional(&app.db)
        .await?
        .ok_or_else(expired)?;
        // Precise enough, without writing for every request.
        let used = sqlx::query(
            "UPDATE sessions SET last_used_at = $1, user_agent = $2
             WHERE token_hash = $3 AND last_used_at < $4",
        )
        .bind(now())
        .bind(user_agent(&parts.headers))
        .bind(&hash)
        .bind(now() - 60_000)
        .execute(&app.db)
        .await?;
        if used.rows_affected() > 0 {
            set_active(&mut *app.db.acquire().await?, &user.id).await?;
        }
        // Changes made offline say whose they are, as someone else may have
        // signed in to the same browser since.
        match parts.headers.get("x-wobbo-user") {
            Some(expected) if expected != user.id.as_str() => Err(expired()),
            _ => {
                crate::demo_accounts::limit_changes(app, &user, parts)?;
                crate::changes::set_actor(&user.id);
                Ok(user)
            }
        }
    }
}

/// A signed in administrator.
pub struct Admin(pub User);

impl FromRequestParts<App> for Admin {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self> {
        let user = User::from_request_parts(parts, app).await?;
        if !user.is_admin.0 {
            return Err(Error::forbidden("Only administrators can do this"));
        }
        Ok(Self(user))
    }
}

pub fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_owned())
}

pub fn set_cookie(app: &App, name: &str, value: &str, max_age_secs: i64) -> HeaderValue {
    let secure = if app.config.secure_cookies() {
        "; Secure"
    } else {
        ""
    };
    format!("{name}={value}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}{secure}")
        .parse()
        .expect("cookie values are plain ASCII")
}

/// 256 bits of randomness as hex.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("system randomness is available");
    hex(&bytes)
}

/// Tokens are random, so a fast hash is enough to keep them out of the database.
pub fn hash_token(token: &str) -> String {
    hex(&Sha256::digest(token))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Password hashing, bounded so that a flood of logins can't exhaust memory.
#[derive(Clone)]
pub struct Passwords {
    slots: Arc<Semaphore>,
    failures: Arc<Mutex<HashMap<String, (u32, i64)>>>,
    options: Current,
    /// Verified against when a user does not exist, to equalize timing.
    dummy: Arc<String>,
}

impl Passwords {
    pub fn new(options: Current) -> Self {
        Self {
            options,
            slots: Arc::new(Semaphore::new(4)),
            failures: Default::default(),
            dummy: Arc::new(hash_blocking("dummy").expect("hashing works")),
        }
    }

    /// This many times the wrong guesses that administrators allow.
    pub fn allowed(&self, times: u32) -> u32 {
        self.options.get().max_wrong as u32 * times
    }

    /// Whether there were too many wrong ones for any of these keys.
    pub fn is_full(&self, keys: &[(String, u32)]) -> bool {
        let failures = self.failures.lock().unwrap();
        let is_full = |(key, max): &(String, u32)| failures.get(key).is_some_and(|(n, _)| n >= max);
        keys.iter().any(is_full)
    }
}

fn hash_blocking(password: &str) -> Result<String> {
    let hash = Argon2::default()
        .hash_password(password.as_bytes())
        .map_err(|err| anyhow::anyhow!("failed to hash password: {err}"))?;
    Ok(hash.to_string())
}

impl Passwords {
    /// Hash a new password, refusing weak ones. See `password::problem`.
    pub async fn hash(&self, password: &str, personal: &[&str]) -> Result<String> {
        if let Some(problem) = password::problem(password, personal) {
            return Err(Error::bad(problem.message()));
        }
        self.hash_any(password).await
    }

    /// The same for passwords that don't have to be strong.
    pub async fn hash_any(&self, password: &str) -> Result<String> {
        // Goes along, as this continues when the client doesn't wait for it.
        let slot = self.slots.clone().acquire_owned().await?;
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            hash_blocking(&password)
        })
        .await?
    }

    async fn verify(&self, password: String, hash: Option<String>) -> Result<bool> {
        let slot = self.slots.clone().acquire_owned().await?;
        let exists = hash.is_some();
        let hash = hash.unwrap_or_else(|| self.dummy.to_string());
        let valid = tokio::task::spawn_blocking(move || {
            let _slot = slot;
            PasswordHash::new(&hash).is_ok_and(|hash| {
                Argon2::default()
                    .verify_password(password.as_bytes(), &hash)
                    .is_ok()
            })
        })
        .await?;
        Ok(valid && exists)
    }

    /// Verify a password, refusing after too many recent failures for any of
    /// these keys, which come with how many are allowed.
    pub async fn verify_limited(
        &self,
        keys: &[(String, u32)],
        password: String,
        hash: Option<String>,
    ) -> Result<bool> {
        self.attempt(keys)?;
        let valid = self.verify(password, hash).await?;
        if valid {
            self.succeed(keys);
        }
        Ok(valid)
    }

    /// Count a guess, up front so that parallel ones can't slip through.
    pub fn attempt(&self, keys: &[(String, u32)]) -> Result<()> {
        let mut failures = self.failures.lock().unwrap();
        let now = now();
        let window = self.options.get().wait_minutes * MINUTE_MS;
        failures.retain(|_, (_, since)| now - *since < window);
        let until = keys.iter().filter_map(|(key, max)| {
            let (count, since) = failures.get(key)?;
            (count >= max).then_some(since + window)
        });
        if let Some(until) = until.max() {
            let minutes = (until - now + MINUTE_MS - 1) / MINUTE_MS;
            return Err(Error::Client(
                StatusCode::TOO_MANY_REQUESTS,
                format!(
                    "Too many attempts, try again in {minutes} {}",
                    if minutes == 1 { "minute" } else { "minutes" }
                ),
            ));
        }
        for (key, _) in keys {
            failures.entry(key.clone()).or_insert((0, now)).0 += 1;
        }
        Ok(())
    }

    /// It was right after all.
    pub fn succeed(&self, keys: &[(String, u32)]) {
        let mut failures = self.failures.lock().unwrap();
        for (key, _) in keys {
            if let Some((count, _)) = failures.get_mut(key) {
                *count = count.saturating_sub(1);
            }
        }
        failures.remove(&keys[0].0);
    }

    /// The same for someone who is signed in. Kept apart from signing in, so
    /// that others can't get in the way by guessing.
    pub async fn verify_own(
        &self,
        user: &User,
        password: String,
        hash: Option<String>,
    ) -> Result<bool> {
        let keys = [(format!("user {}", user.id), self.allowed(1))];
        self.verify_limited(&keys, password, hash).await
    }
}

/// Where a request comes from, for limits and logs.
pub struct ClientIp(pub String);

impl FromRequestParts<App> for ClientIp {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Self::Rejection> {
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        let Some(ConnectInfo(peer)) = peer else {
            return Ok(Self("unknown".into()));
        };
        let ip = peer.ip().to_canonical();
        let values = parts.headers.get_all("x-forwarded-for").iter();
        let forwarded: Vec<_> = values
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .map(|value| value.trim().parse().ok())
            .collect();
        Ok(Self(app.config.proxies.visitor(ip, &forwarded).to_string()))
    }
}

/// What to count attempts by. With IPv6 everyone has a whole network of
/// addresses to choose from, so that counts as one.
pub fn network(ip: &str) -> String {
    match ip.parse() {
        Ok(IpAddr::V6(ip)) => {
            let [a, b, c, d, ..] = ip.segments();
            format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
        }
        _ => ip.to_owned(),
    }
}

pub fn clean_email(email: &str) -> Result<String> {
    let email = email.trim().to_lowercase();
    let valid = email.len() <= 254
        && !email.contains(char::is_control)
        && !email.contains(char::is_whitespace)
        && email
            .split_once('@')
            .is_some_and(|(user, host)| !user.is_empty() && !host.is_empty());
    valid
        .then_some(email)
        .ok_or_else(|| Error::bad("Enter a valid email address"))
}

/// Trim user supplied text and check its length.
pub fn clean_text(text: &str, what: &str, max: usize) -> Result<String> {
    let text = text.trim().replace('\0', "");
    if text.is_empty() {
        return Err(Error::bad(format!("{what} can't be empty")));
    }
    if text.chars().count() > max {
        return Err(Error::bad(format!("{what} is too long")));
    }
    Ok(text)
}

pub async fn needs_setup(conn: &mut Conn) -> Result<bool> {
    let any: Option<String> = sqlx::query_scalar("SELECT id FROM users LIMIT 1")
        .fetch_optional(conn)
        .await?;
    Ok(any.is_none())
}

pub struct NewUser {
    pub email: String,
    pub name: String,
    pub password_hash: Option<String>,
    pub oidc_subject: Option<String>,
    pub is_admin: bool,
}

/// Create a user along with their inbox.
pub async fn create_user(conn: &mut Conn, user: NewUser) -> Result<String> {
    let taken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE email = $1")
        .bind(&user.email)
        .fetch_one(&mut *conn)
        .await?;
    if taken > 0 {
        return Err(Error::conflict(
            "There is already an account with this email address",
        ));
    }
    let id = new_id();
    sqlx::query(
        "INSERT INTO users (id, email, name, password_hash, oidc_subject, is_admin, disabled, created_at)
         VALUES ($1, $2, $3, $4, $5, $6, 0, $7)",
    )
    .bind(&id)
    .bind(user.email)
    .bind(user.name)
    .bind(user.password_hash)
    .bind(user.oidc_subject)
    .bind(user.is_admin as i64)
    .bind(now())
    .execute(&mut *conn)
    .await?;
    crate::projects::insert(conn, new_id(), &id, "Inbox", "gray", "list", true).await?;
    Ok(id)
}

/// How the browser introduces itself, to describe the session with.
fn user_agent(headers: &HeaderMap) -> String {
    let value = headers.get(header::USER_AGENT);
    let value = value.and_then(|value| value.to_str().ok());
    value.unwrap_or_default().chars().take(300).collect()
}

async fn set_active(conn: &mut Conn, user_id: &str) -> Result<()> {
    sqlx::query("UPDATE users SET last_active_at = $1 WHERE id = $2")
        .bind(now())
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Start a session and return the cookie for it.
pub async fn start_session(
    app: &App,
    conn: &mut Conn,
    headers: &HeaderMap,
    user_id: &str,
) -> Result<HeaderValue> {
    sqlx::query("DELETE FROM sessions WHERE expires_at < $1")
        .bind(now())
        .execute(&mut *conn)
        .await?;
    set_active(conn, user_id).await?;
    if app.options().maintenance {
        let is_admin: i64 = sqlx::query_scalar("SELECT is_admin FROM users WHERE id = $1")
            .bind(user_id)
            .fetch_one(&mut *conn)
            .await?;
        if is_admin == 0 {
            app.require_open()?;
        }
    }
    let token = random_token();
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, expires_at, user_agent, created_at, last_used_at)
         SELECT $1, id, CASE WHEN demo_until < $3 THEN demo_until ELSE $3 END, $4, $5, $5
         FROM users WHERE id = $2",
    )
        .bind(hash_token(&token))
        .bind(user_id)
        .bind(now() + app.options().session_days * DAY_MS)
        .bind(user_agent(headers))
        .bind(now())
        .execute(conn)
        .await?;
    Ok(set_cookie(
        app,
        "session",
        &token,
        app.options().session_days * 24 * 60 * 60,
    ))
}

pub fn require_password_login(app: &App) -> Result<()> {
    if !app.config.password_login {
        return Err(Error::forbidden("Signing in with a password is disabled"));
    }
    Ok(())
}

/// What the sign in page needs to know.
pub async fn info(State(app): State<App>) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let sso = app.config.oidc.as_ref();
    // With only single sign-on, groups can decide who the administrator is.
    let options = app.options();
    let by_group = !app.config.password_login && app.config.admin_by_group();
    Ok(Json(json!({
        "needs_setup": !by_group && needs_setup(&mut conn).await?,
        "open_signup": app.options().open_signup,
        "password_login": app.config.password_login,
        "forgot_password": app.config.password_login && app.mail.enabled(),
        // Who creates an account chooses a password after that.
        "verify_email": app.confirms_email(),
        "name": options.name,
        "text": options.sign_in_text,
        "back_url": options.back_url,
        "back_text": options.back_text,
        "theme": options.theme,
        "accent": options.accent,
        "maintenance": options.closed(),
        // Older servers can't hand over signing in to an app.
        "app": true,
        "demo": crate::demo_accounts::describe(&app),
        "hide_sign_in": app.config.hide_sign_in,
        "sso": sso.map(|oidc| &oidc.name),
        "sso_button": sso.map(|oidc| &oidc.button),
        "sso_auto": sso.is_some_and(|oidc| oidc.auto_redirect),
        "sso_logout": sso.and_then(|oidc| oidc.logout_url.as_ref()),
    })))
}

#[derive(Deserialize)]
pub struct Register {
    email: String,
    name: String,
    /// Chosen later when the address has to be confirmed.
    #[serde(default)]
    password: String,
    invite: Option<String>,
}

/// Check whether someone can create an account. Returns whether it is the first
/// one, and the invite if there is one.
pub async fn may_register(
    app: &App,
    conn: &mut Conn,
    token: Option<&str>,
) -> Result<(bool, Option<invites::Invite>)> {
    let setup = needs_setup(conn).await?;
    let invite = match token {
        Some(token) => Some(invites::find(conn, token).await?),
        None => None,
    };
    let invited = invite.as_ref().is_some_and(|invite| invite.allow_signup.0);
    if !(setup || app.options().open_signup || invited) {
        return Err(Error::forbidden("You need an invite to create an account"));
    }
    Ok((setup, invite))
}

pub async fn register(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(input): Json<Register>,
) -> Result<Response> {
    require_password_login(&app)?;
    let email = clean_email(&input.email)?;
    let name = clean_text(&input.name, "Name", 100)?;

    // Check permission first, hashing is expensive.
    let mut conn = app.db.acquire().await?;
    let (setup, invite) = may_register(&app, &mut conn, input.invite.as_deref()).await?;
    drop(conn);
    if !setup && !invite.is_some_and(|invite| invite.allow_signup.0) {
        let key = format!("register {}", network(&ip));
        app.guests.check(key, MAX_SIGNUPS, 60 * 60 * 1000)?;
    }
    // The first one sets up the server, which is when email may not work yet.
    if !setup && app.confirms_email() {
        confirm::start_account(&app, &ip, email, name, input.invite).await?;
        return Ok(Json(json!({ "confirm": true })).into_response());
    }
    let password_hash = app
        .passwords
        .hash(&input.password, &[&input.name, &email])
        .await?;

    // Again, as someone else may have been first.
    let mut tx = app.write().await?;
    let (setup, invite) = may_register(&app, &mut tx, input.invite.as_deref()).await?;
    let user = NewUser {
        email,
        name,
        password_hash: Some(password_hash),
        oidc_subject: None,
        is_admin: setup,
    };
    let (id, result) = join(&mut tx, user, invite).await?;
    let cookie = start_session(&app, &mut tx, &headers, &id).await?;
    tx.commit().await?;
    if let Some(project) = &result.project_id {
        app.notify_project(project).await?;
    }
    Ok(([(header::SET_COOKIE, cookie)], Json(result)).into_response())
}

/// What a new account came for, to show that first.
#[derive(Serialize)]
pub struct Joined {
    pub project_id: Option<String>,
    setup: bool,
}

/// Create an account, and use the invite for it. Returns its ID too.
pub async fn join(
    conn: &mut Conn,
    user: NewUser,
    invite: Option<invites::Invite>,
) -> Result<(String, Joined)> {
    let setup = user.is_admin;
    let id = create_user(conn, user).await?;
    if let Some(invite) = &invite {
        invites::consume(conn, invite, &id).await?;
    }
    let action = match &invite {
        Some(_) => "Created an account with an invite",
        None => "Created an account",
    };
    audit::record(conn, Area::Accounts, &id, action).await?;
    let project_id = invite.and_then(|invite| invite.project_id);
    Ok((id, Joined { project_id, setup }))
}

#[derive(Deserialize)]
pub struct Login {
    email: String,
    password: String,
    /// For two-step sign-in, once the server asked for it.
    code: Option<String>,
}

pub async fn login(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(input): Json<Login>,
) -> Result<Response> {
    require_password_login(&app)?;
    let wrong = || Error::unauthorized("Wrong email address or password");
    let email = clean_email(&input.email).map_err(|_| wrong())?;
    let user: Option<(String, Option<String>)> =
        sqlx::query_as("SELECT id, password_hash FROM users WHERE email = $1 AND disabled = 0")
            .bind(&email)
            .fetch_optional(&app.db)
            .await?;
    let (id, hash) = user.unzip();
    // Guesses from elsewhere don't lock someone out, until there are a lot.
    let from = network(&ip);
    let keys = [
        (format!("{email} {from}"), app.passwords.allowed(1)),
        (format!("ip {from}"), app.passwords.allowed(5)),
        (format!("email {email}"), app.passwords.allowed(10)),
    ];
    if !app
        .passwords
        .verify_limited(&keys, input.password, hash.clone().flatten())
        .await?
    {
        tracing::warn!("failed to sign in as {email:?} from {ip}");
        let mut conn = app.db.acquire().await?;
        let mut actions = vec![audit::FAILED_SIGN_IN];
        // The ones that are refused from now on aren't in the log.
        if app.passwords.is_full(&keys) {
            tracing::warn!("too many wrong passwords for {email:?} from {ip}, refusing more");
            actions.push("Has to wait after too many wrong passwords");
        }
        for action in actions {
            match &id {
                Some(id) => audit::record(&mut conn, Area::SignIn, id, action).await?,
                None => audit::record_other(&mut conn, Area::SignIn, "", &email, action).await?,
            }
        }
        return Err(wrong());
    }
    let id = id.ok_or_else(wrong)?;
    let left = match two_step::check(&app, &id, input.code.as_deref()).await? {
        Passed::NeedsCode => return Ok(Json(json!({ "code_required": true })).into_response()),
        Passed::WithBackupCode(left) => Some(left),
        Passed::Normally => None,
    };
    let mut tx = app.write().await?;
    // It may have been changed since, to keep out who knows this one.
    let same: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users WHERE id = $1 AND password_hash = $2 AND disabled = 0",
    )
    .bind(&id)
    .bind(hash.flatten())
    .fetch_one(&mut *tx)
    .await?;
    if same == 0 {
        return Err(wrong());
    }
    let cookie = start_session(&app, &mut tx, &headers, &id).await?;
    audit::record(&mut tx, Area::SignIn, &id, "Signed in").await?;
    tx.commit().await?;
    let cookie = [(header::SET_COOKIE, cookie)];
    Ok(match left {
        Some(left) => (cookie, Json(json!({ "codes_left": left }))).into_response(),
        None => (cookie, StatusCode::NO_CONTENT).into_response(),
    })
}

pub async fn logout(State(app): State<App>, headers: HeaderMap) -> Result<Response> {
    if let Some(token) = cookie(&headers, "session") {
        let mut conn = app.db.acquire().await?;
        let user: Option<String> =
            sqlx::query_scalar("DELETE FROM sessions WHERE token_hash = $1 RETURNING user_id")
                .bind(hash_token(&token))
                .fetch_optional(&mut *conn)
                .await?;
        if let Some(user) = user {
            audit::record(&mut conn, Area::SignIn, &user, "Signed out").await?;
        }
    }
    let cookie = set_cookie(&app, "session", "", 0);
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

#[derive(Deserialize)]
pub struct UpdateMe {
    name: Option<String>,
    /// Preferences to change, others stay as they are.
    settings: Option<serde_json::Map<String, serde_json::Value>>,
}

pub async fn update_me(
    State(app): State<App>,
    user: User,
    Json(input): Json<UpdateMe>,
) -> Result<StatusCode> {
    let name = clean_text(input.name.as_ref().unwrap_or(&user.name), "Name", 100)?;
    let mut tx = app.write().await?;
    if name != user.name {
        let action = format!("Changed their name to {name}");
        audit::record(&mut tx, Area::Accounts, &user.id, &action).await?;
    }
    sqlx::query("UPDATE users SET name = $1 WHERE id = $2")
        .bind(name)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    if let Some(mut changes) = input.settings {
        // Read these again now that the row is locked.
        let current: String = sqlx::query_scalar("SELECT settings FROM users WHERE id = $1")
            .bind(&user.id)
            .fetch_one(&mut *tx)
            .await?;
        let mut settings = Settings::from(current).0;
        // Views of other pages stay too, as the client may not know the latest ones.
        if let (Some(serde_json::Value::Object(views)), Some(serde_json::Value::Object(changed))) =
            (settings.get_mut("views"), changes.get_mut("views"))
        {
            views.append(changed);
            changes.remove("views");
        }
        settings.extend(changes);
        let text = serde_json::Value::Object(settings).to_string();
        if text.len() > 4000 {
            return Err(Error::bad("Too many settings"));
        }
        sqlx::query("UPDATE users SET settings = $1 WHERE id = $2")
            .bind(text)
            .bind(&user.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ChangeEmail {
    email: String,
    password: String,
}

pub async fn change_email(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    user: User,
    Json(input): Json<ChangeEmail>,
) -> Result<Json<Value>> {
    require_password_login(&app)?;
    let email = clean_email(&input.email)?;
    let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(&user.id)
        .fetch_one(&app.db)
        .await?;
    if !app
        .passwords
        .verify_own(&user, input.password, hash)
        .await?
    {
        return Err(Error::bad("Your current password is wrong"));
    }
    let confirm = email != user.email && app.confirms_email();
    if confirm {
        require_free(&mut *app.db.acquire().await?, &user.id, &email).await?;
        confirm::start_change(&app, &ip, &user, email).await?;
    } else {
        let mut tx = app.write().await?;
        set_email(&mut tx, &user.id, &email).await?;
        tx.commit().await?;
        app.hub.notify([user.id]);
    }
    Ok(Json(json!({ "confirm": confirm })))
}

async fn require_free(conn: &mut Conn, user_id: &str, email: &str) -> Result<()> {
    let taken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE email = $1 AND id <> $2")
        .bind(email)
        .bind(user_id)
        .fetch_one(conn)
        .await?;
    if taken > 0 {
        return Err(Error::bad(
            "There is already an account with this email address",
        ));
    }
    Ok(())
}

/// Change the address of someone, and return the one from before.
pub async fn set_email(conn: &mut Conn, user_id: &str, email: &str) -> Result<String> {
    require_free(conn, user_id, email).await?;
    let before: String = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&mut *conn)
        .await?;
    let action = format!("Changed their email address to {email}");
    audit::record(conn, Area::Accounts, user_id, &action).await?;
    sqlx::query("UPDATE users SET email = $1 WHERE id = $2")
        .bind(email)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    for sql in [
        // Those went to the old address, which may be of someone else by now.
        "DELETE FROM password_resets WHERE user_id = $1",
        "DELETE FROM email_confirmations WHERE user_id = $1",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *conn).await?;
    }
    Ok(before)
}

#[derive(Deserialize)]
pub struct ChangePassword {
    current: Option<String>,
    password: String,
    /// Also end access that doesn't use the password.
    #[serde(default)]
    revoke_keys: bool,
}

/// Change or set the password. Signs out all other sessions.
pub async fn change_password(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
    Json(input): Json<ChangePassword>,
) -> Result<Response> {
    require_password_login(&app)?;
    let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(&user.id)
        .fetch_one(&app.db)
        .await?;
    if hash.is_some() {
        let current = input.current.unwrap_or_default();
        if !app.passwords.verify_own(&user, current, hash).await? {
            return Err(Error::bad("Your current password is wrong"));
        }
    } else if user.has_sso.0
        && let Some(provider) = &app.config.oidc
        && !oidc::is_confirmed(&app, &user, &headers).await?
    {
        // Whoever finds a signed in device shouldn't be able to keep access.
        return Err(Error::forbidden(format!(
            "Confirm that it's you with {} first",
            provider.name
        )));
    }
    let hash = app
        .passwords
        .hash(&input.password, &[&user.name, &user.email])
        .await?;
    let mut tx = app.write().await?;
    // This device gets another session, which has its notifications from then on.
    let session = cookie(&headers, "session").map(|token| hash_token(&token));
    let targets: Vec<String> = sqlx::query_scalar(
        "UPDATE notify_targets SET session_hash = NULL WHERE user_id = $1 AND session_hash = $2
         RETURNING id",
    )
    .bind(&user.id)
    .bind(session)
    .fetch_all(&mut *tx)
    .await?;
    set_password(&mut tx, &user.id, &hash).await?;
    if input.revoke_keys {
        revoke_keys(&mut tx, &user.id).await?;
    }
    let action = match input.revoke_keys {
        true => "Changed their password, and ended access for other apps",
        false => "Changed their password",
    };
    audit::record(&mut tx, Area::Accounts, &user.id, action).await?;
    let cookie = start_session(&app, &mut tx, &headers, &user.id).await?;
    for target in targets {
        // It's the only session now.
        sqlx::query(
            "UPDATE notify_targets SET session_hash =
                (SELECT token_hash FROM sessions WHERE user_id = $1) WHERE id = $2",
        )
        .bind(&user.id)
        .bind(target)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

/// End access that doesn't use the password.
async fn revoke_keys(conn: &mut Conn, user_id: &str) -> Result<()> {
    for sql in [
        "DELETE FROM api_keys WHERE user_id = $1",
        "DELETE FROM webhooks WHERE user_id = $1",
        // Browsers go along with their session.
        "DELETE FROM notify_targets WHERE user_id = $1 AND kind = 'ntfy'",
        "DELETE FROM wall_displays WHERE user_id = $1",
        "UPDATE users SET calendar_token_hash = NULL WHERE id = $1",
        // It can copy everything to an account of someone else.
        "DELETE FROM account_syncs WHERE user_id = $1",
        "DELETE FROM invites WHERE created_by = $1",
        // These can be turned on again.
        "UPDATE guest_links SET enabled = 0 WHERE created_by = $1",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *conn).await?;
    }
    for problem in ["sync", "sync_off"] {
        notices::solved(conn, user_id, problem).await?;
    }
    Ok(())
}

/// End every way to get into an account, also with a password.
pub async fn end_access(conn: &mut Conn, user_id: &str) -> Result<()> {
    revoke_keys(conn, user_id).await?;
    for sql in [
        "UPDATE users SET password_hash = NULL WHERE id = $1",
        "DELETE FROM sessions WHERE user_id = $1",
        "DELETE FROM password_resets WHERE user_id = $1",
        "DELETE FROM email_confirmations WHERE user_id = $1",
        "DELETE FROM two_step WHERE user_id = $1",
        "DELETE FROM oidc_flows WHERE link_user_id = $1",
    ] {
        sqlx::query(sql).bind(user_id).execute(&mut *conn).await?;
    }
    Ok(())
}

/// Store a new password hash, ending all sessions and pending resets.
async fn set_password(conn: &mut Conn, user_id: &str, hash: &str) -> Result<()> {
    sqlx::query("UPDATE users SET password_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM sessions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM password_resets WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    // These were started with the old one.
    sqlx::query("DELETE FROM email_confirmations WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM oidc_flows WHERE link_user_id = $1")
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Create a one-time token that lets someone choose a new password.
pub async fn create_reset(conn: &mut Conn, user_id: &str) -> Result<String> {
    create_reset_for(conn, user_id, DAY_MS).await
}

async fn create_reset_for(conn: &mut Conn, user_id: &str, period: i64) -> Result<String> {
    let token = random_token();
    sqlx::query(
        "INSERT INTO password_resets (token_hash, user_id, expires_at) VALUES ($1, $2, $3)",
    )
    .bind(hash_token(&token))
    .bind(user_id)
    .bind(now() + period)
    .execute(conn)
    .await?;
    Ok(token)
}

#[derive(Deserialize)]
pub struct Forgot {
    email: String,
}

/// Mail someone a link to choose a new password. The answer doesn't tell
/// whether there is an account, and neither does how long it takes.
pub async fn forgot_password(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Json(input): Json<Forgot>,
) -> Result<StatusCode> {
    require_password_login(&app)?;
    if !app.mail.enabled() {
        return Err(Error::bad("Email isn't set up on this server"));
    }
    let email = clean_email(&input.email)?;
    let from = network(&ip);
    app.guests.check(format!("forgot ip {from}"), 20, HOUR_MS)?;
    app.guests.check(format!("forgot {email}"), 4, HOUR_MS)?;
    crate::changes::spawn_as_actor(async move {
        if let Err(error) = mail_reset(&app, &email).await {
            tracing::warn!("failed to send a password reset link: {error:?}");
        }
    });
    Ok(StatusCode::NO_CONTENT)
}

async fn mail_reset(app: &App, email: &str) -> Result<()> {
    let mut tx = app.write().await?;
    let user: Option<(String, i64)> = sqlx::query_as(
        "SELECT id, CASE WHEN password_hash IS NULL AND oidc_subject IS NOT NULL
             THEN CAST(1 AS BIGINT) ELSE CAST(0 AS BIGINT) END
         FROM users WHERE email = $1 AND disabled = 0 AND demo_until IS NULL",
    )
    .bind(email)
    .fetch_optional(&mut *tx)
    .await?;
    let action = "Asked for a link to choose a new password";
    let Some((id, only_sso)) = user else {
        audit::record_other(&mut tx, Area::Accounts, "", email, action).await?;
        tx.commit().await?;
        return Ok(());
    };
    audit::record(&mut tx, Area::Accounts, &id, action).await?;
    // The provider decides who gets in, so a password can't be a way around it.
    let token = match only_sso {
        0 => Some(create_reset_for(&mut tx, &id, HOUR_MS).await?),
        _ => None,
    };
    tx.commit().await?;
    let name = app.options().name.clone();
    let url = &app.config.public_url;
    let (text, (label, link)) = match token {
        Some(token) => (
            format!(
                "Someone asked for a new password for your account on {name}. Open this link to choose one. \
                 It works once, for an hour.\n\nIf this wasn't you, you don't have to do anything."
            ),
            ("Choose a password", format!("{url}/reset/{token}")),
        ),
        None => {
            let sso = app
                .config
                .oidc
                .as_ref()
                .map_or("single sign-on", |oidc| &oidc.name);
            (
                format!(
                    "Someone asked for a new password for your account on {name}. \
                     It doesn't have one, as you sign in with {sso}."
                ),
                ("Open the app", url.clone()),
            )
        }
    };
    let subject = format!("Your password for {name}");
    let accent = crate::mail::Accent::named(&app.options().accent);
    app.mail
        .send(email, &subject, &text, Some((label, &link)), accent)
        .await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct Reset {
    token: String,
    password: String,
    /// For two-step sign-in, which a link is no way around.
    code: Option<String>,
    /// Also end access with anything else.
    #[serde(default)]
    revoke_keys: bool,
}

/// The ID, name and email address of who a link to choose a new password is for.
async fn find_reset(app: &App, token: &str) -> Result<(String, String, String)> {
    let user: Option<(String, String, String)> = sqlx::query_as(
        "SELECT u.id, u.name, u.email FROM password_resets r JOIN users u ON u.id = r.user_id
         WHERE r.token_hash = $1 AND r.expires_at > $2 AND u.disabled = 0",
    )
    .bind(hash_token(token))
    .bind(now())
    .fetch_optional(&app.db)
    .await?;
    user.ok_or_else(|| Error::bad("This link is invalid or has expired"))
}

/// Who a link is for, which also tells whether it still works. That doesn't use it up.
pub async fn show_reset(State(app): State<App>, Path(token): Path<String>) -> Result<Json<Value>> {
    require_password_login(&app)?;
    let (id, name, email) = find_reset(&app, &token).await?;
    let two_step = two_step::is_on(&app, &id).await?;
    Ok(Json(
        json!({ "name": name, "email": email, "two_step": two_step }),
    ))
}

pub async fn reset_password(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Reset>,
) -> Result<Response> {
    require_password_login(&app)?;
    let (user_id, name, email) = find_reset(&app, &input.token).await?;
    let hash = app
        .passwords
        .hash(&input.password, &[&name, &email])
        .await?;
    if let Passed::NeedsCode = two_step::check(&app, &user_id, input.code.as_deref()).await? {
        return Err(Error::bad("Enter a code from your authenticator app too"));
    }
    let mut tx = app.write().await?;
    let used = sqlx::query("DELETE FROM password_resets WHERE token_hash = $1")
        .bind(hash_token(&input.token))
        .execute(&mut *tx)
        .await?;
    if used.rows_affected() == 0 {
        return Err(Error::bad("This link is invalid or has expired"));
    }
    set_password(&mut tx, &user_id, &hash).await?;
    let cookie = start_session(&app, &mut tx, &headers, &user_id).await?;
    if input.revoke_keys {
        revoke_keys(&mut tx, &user_id).await?;
    }
    let action = match input.revoke_keys {
        true => "Chose a new password with a reset link, and ended other access",
        false => "Chose a new password with a reset link",
    };
    audit::record(&mut tx, Area::Accounts, &user_id, action).await?;
    tx.commit().await?;
    // Makes other devices notice right away that they are signed out.
    app.hub.notify([user_id]);
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}
