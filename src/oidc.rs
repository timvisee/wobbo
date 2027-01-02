//! OpenID Connect single sign-on: authorization code flow with PKCE.

use anyhow::{Context, anyhow};
use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse, UserInfoClaims,
    core::{
        CoreAuthPrompt, CoreAuthenticationFlow, CoreClient, CoreGenderClaim, CoreProviderMetadata,
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{self, ClientIp, NewUser, User, hash_token},
    config::OidcConfig,
    db::now,
    error::{Error, Result},
    invites,
};

const FLOW_COOKIE: &str = "sso_state";
/// Tells the sign-in page what went wrong.
const ERROR_COOKIE: &str = "sso_error";
/// Before a path to return to, when the link came from elsewhere.
const FROM_ELSEWHERE: &str = "?";
const FLOW_MINUTES: i64 = 10;
/// How long after signing in again someone can choose a password.
const CONFIRMED_MINUTES: i64 = 10;
/// How much the clock of the provider can be behind.
const CLOCKS_MS: i64 = 2 * 60_000;
/// How often someone can start signing in per minute.
const MAX_STARTS: u32 = 30;

fn http_client() -> Result<reqwest::Client> {
    // Redirects are disabled as following them could be used to reach
    // internal services.
    Ok(reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(15))
        .build()?)
}

/// Discover the provider and build a client. A macro because the client type
/// encodes which endpoints are known, which makes it impractical to name.
macro_rules! client {
    ($app:expr, $config:expr, $http:expr) => {{
        let issuer = IssuerUrl::new($config.issuer.clone())?;
        let metadata = CoreProviderMetadata::discover_async(issuer, $http)
            .await
            .context("failed to discover the single sign-on provider")?;
        CoreClient::from_provider_metadata(
            metadata,
            ClientId::new($config.client_id.clone()),
            Some(ClientSecret::new($config.client_secret.clone())),
        )
        .set_redirect_uri(RedirectUrl::new(format!(
            "{}/api/auth/sso/callback",
            $app.config.public_url
        ))?)
    }};
}

fn config(app: &App) -> Result<&OidcConfig> {
    app.config.oidc.as_ref().ok_or_else(Error::not_found)
}

#[derive(Deserialize)]
pub struct Start {
    /// Path to return to.
    #[serde(default)]
    to: String,
}

pub async fn start(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Query(query): Query<Start>,
) -> Response {
    let mut to = local_path(&query.to).to_owned();
    if !is_from_here(&app, &headers) {
        to.insert_str(0, FROM_ELSEWHERE);
    }
    match begin(&app, &ip, Purpose::SignIn, &to).await {
        Ok((url, cookie)) => ([(header::SET_COOKIE, cookie)], Redirect::to(&url)).into_response(),
        Err(error) => fail(error),
    }
}

/// What someone goes to the provider for.
enum Purpose {
    SignIn,
    Connect(String),
    /// Show that it's still them.
    Confirm(String),
}

#[derive(Deserialize)]
pub struct Confirm {
    #[serde(default)]
    password: String,
}

/// Whoever finds a signed in device shouldn't be able to keep access by
/// connecting their own identity.
pub async fn confirm(app: &App, user: &User, password: String) -> Result<()> {
    if !user.has_password.0 || !app.config.password_login {
        return Ok(());
    }
    let hash: Option<String> = sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
        .bind(&user.id)
        .fetch_one(&app.db)
        .await?;
    if app.passwords.verify_own(user, password, hash).await? {
        return Ok(());
    }
    Err(Error::bad("Your current password is wrong"))
}

/// Attach an identity to the account. Answers with where to go for that.
pub async fn connect(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    user: User,
    Json(input): Json<Confirm>,
) -> Result<Response> {
    config(&app)?;
    confirm(&app, &user, input.password).await?;
    let (url, cookie) = begin(&app, &ip, Purpose::Connect(user.id), "/settings/account").await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "url": url }))).into_response())
}

/// Let someone without a password sign in again, which shows that it's them. They
/// can choose a password after that.
pub async fn confirm_again(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    user: User,
) -> Result<Response> {
    config(&app)?;
    if !user.has_sso.0 {
        return Err(Error::bad("Your account isn't connected"));
    }
    let to = "/settings/account#password";
    let (url, cookie) = begin(&app, &ip, Purpose::Confirm(user.id), to).await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "url": url }))).into_response())
}

/// Whether whoever uses this browser signed in again just now.
pub async fn is_confirmed(app: &App, user: &User, headers: &HeaderMap) -> Result<bool> {
    let Some(session) = auth::cookie(headers, "session") else {
        return Ok(false);
    };
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT confirmed_at FROM sessions
         WHERE token_hash = $1 AND user_id = $2 AND confirmed_at > $3",
    )
    .bind(hash_token(&session))
    .bind(&user.id)
    .bind(now() - CONFIRMED_MINUTES * 60_000)
    .fetch_optional(&app.db)
    .await?;
    Ok(found.is_some())
}

/// Gives the address to go to, and the cookie to come back with.
async fn begin(app: &App, ip: &str, purpose: Purpose, to: &str) -> Result<(String, HeaderValue)> {
    let config = config(app)?;
    // Each of these makes a request to the provider.
    let key = format!("sso {}", auth::network(ip));
    app.guests.check(key, MAX_STARTS, 60_000)?;
    let http = http_client()?;
    let client = client!(app, config, &http);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let scopes = config.scopes.iter().filter(|scope| *scope != "openid");
    let mut request = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scopes(scopes.cloned().map(Scope::new))
        .set_pkce_challenge(challenge);
    let (link_user, confirms) = match purpose {
        Purpose::SignIn => (None, false),
        Purpose::Connect(user) => (Some(user), false),
        Purpose::Confirm(user) => (Some(user), true),
    };
    if confirms {
        // Don't go along with who is signed in there already.
        request = request
            .add_prompt(CoreAuthPrompt::Login)
            .set_max_age(std::time::Duration::ZERO);
    }
    let (url, state, nonce) = request.url();

    sqlx::query("DELETE FROM oidc_flows WHERE expires_at < $1")
        .bind(now())
        .execute(&app.db)
        .await?;
    sqlx::query(
        "INSERT INTO oidc_flows (state_hash, nonce, pkce_verifier, link_user_id, return_to, expires_at, confirms)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(hash_token(state.secret()))
    .bind(nonce.secret())
    .bind(verifier.secret())
    .bind(link_user)
    .bind(to)
    .bind(now() + FLOW_MINUTES * 60 * 1000)
    .bind(confirms as i64)
    .execute(&app.db)
    .await?;
    let cookie = auth::set_cookie(app, FLOW_COOKIE, state.secret(), FLOW_MINUTES * 60);
    Ok((url.to_string(), cookie))
}

/// Whether someone clicked on this in the app, rather than on another site or in
/// an email.
fn is_from_here(app: &App, headers: &HeaderMap) -> bool {
    if let Some(site) = headers.get("sec-fetch-site") {
        return site == "same-origin";
    }
    // Browsers only send that one with HTTPS.
    let from = headers.get(header::REFERER);
    let from = from.and_then(|from| from.to_str().ok()).unwrap_or_default();
    from.starts_with(&format!("{}/", app.config.origin()))
}

#[derive(Deserialize)]
pub struct Callback {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    error_description: Option<String>,
}

pub async fn callback(
    State(app): State<App>,
    headers: HeaderMap,
    Query(query): Query<Callback>,
) -> Response {
    finish(&app, &headers, query).await.unwrap_or_else(fail)
}

/// The browser navigates here, so show errors on the sign in page.
fn fail(error: Error) -> Response {
    let message = match error {
        Error::Client(_, message) => message,
        Error::Internal(error) => {
            tracing::error!("single sign-on failed: {error:#}");
            "Single sign-on failed, check the server log for details".to_owned()
        }
    };
    // Not in the address, or anyone could make a link that shows their own text.
    let cookie = serde_urlencoded::to_string([(ERROR_COOKIE, message)]).unwrap_or_default();
    let cookie = format!("{cookie}; Path=/; Max-Age=60; SameSite=Lax");
    let headers = [(header::SET_COOKIE, cookie)];
    (headers, Redirect::to("/?sso_error")).into_response()
}

async fn finish(app: &App, headers: &HeaderMap, query: Callback) -> Result<Response> {
    let config = config(app)?;
    let expired = || Error::bad("Signing in took too long, please try again");
    let state = query.state.ok_or_else(expired)?;
    // The cookie proves that this browser started the flow.
    if auth::cookie(headers, FLOW_COOKIE).as_deref() != Some(state.as_str()) {
        return Err(expired());
    }
    let flow: Option<(String, String, Option<String>, String, i64, i64)> = sqlx::query_as(
        "DELETE FROM oidc_flows WHERE state_hash = $1 AND expires_at > $2
         RETURNING nonce, pkce_verifier, link_user_id, return_to, confirms, expires_at",
    )
    .bind(hash_token(&state))
    .bind(now())
    .fetch_optional(&app.db)
    .await?;
    let (nonce, verifier, link_user, return_to, confirms, until) = flow.ok_or_else(expired)?;
    if let Some(error) = query.error {
        let reason = query.error_description.unwrap_or(error);
        return Err(Error::bad(format!("Signing in was refused: {reason}")));
    }
    let (from_here, return_to) = match return_to.strip_prefix(FROM_ELSEWHERE) {
        Some(to) => (false, to.to_owned()),
        None => (true, return_to),
    };

    let http = http_client()?;
    let client = client!(app, config, &http);
    let tokens = client
        .exchange_code(AuthorizationCode::new(query.code.ok_or_else(expired)?))?
        .set_pkce_verifier(PkceCodeVerifier::new(verifier))
        .request_async(&http)
        .await
        .context("failed to exchange the authorization code")?;
    let id_token = tokens
        .id_token()
        .ok_or_else(|| anyhow!("the provider returned no ID token"))?;
    let claims = id_token
        .claims(&client.id_token_verifier(), &Nonce::new(nonce))
        .context("failed to verify the ID token")?;
    // Not all providers, Authelia among them, put the profile in the ID token.
    let info: UserInfoClaims<OtherClaims, CoreGenderClaim> = client
        .user_info(
            tokens.access_token().clone(),
            Some(claims.subject().clone()),
        )?
        .request_async(&http)
        .await
        .context("failed to fetch user info")?;

    // Either can have the groups. The signature of the token was checked above.
    let access = config.access(&[
        &info.additional_claims().0,
        &unverified_claims(&id_token.to_string())?,
    ]);
    if !access.allowed {
        let mut conn = app.db.acquire().await?;
        let email = info.email().map(|email| email.to_string());
        let action = format!("Refused by {}, not in an allowed group", config.name);
        let email = email.unwrap_or_default();
        audit::record_other(&mut conn, Area::SignIn, "", &email, &action).await?;
        return Err(Error::forbidden(format!(
            "Your {} account has no access to {}",
            config.name,
            app.options().name
        )));
    }
    let identity = Identity {
        subject: format!("{} {}", claims.issuer().as_str(), claims.subject().as_str()),
        email: info.email().map(|email| email.to_string()),
        email_verified: info.email_verified() == Some(true),
        name: info
            .name()
            .and_then(|name| name.get(None))
            .map(|name| name.to_string())
            .or_else(|| info.preferred_username().map(|name| name.to_string())),
    };
    if confirms != 0 {
        // Not all providers say when, or go along with asking again.
        let started = until - FLOW_MINUTES * 60_000;
        if (claims.auth_time()).is_some_and(|at| at.timestamp_millis() < started - CLOCKS_MS) {
            return Err(Error::bad(format!(
                "{} didn't ask you to sign in again. Sign out there and try once more",
                config.name
            )));
        }
        let session = auth::cookie(headers, "session").unwrap_or_default();
        let done = sqlx::query(
            "UPDATE sessions SET confirmed_at = $1 WHERE token_hash = $2 AND user_id = $3
             AND user_id IN (SELECT id FROM users WHERE oidc_subject = $4)",
        )
        .bind(now())
        .bind(hash_token(&session))
        .bind(link_user)
        .bind(&identity.subject)
        .execute(&app.db)
        .await?;
        if done.rows_affected() == 0 {
            return Err(Error::bad(format!(
                "Sign in with the {} account that is connected to yours",
                config.name
            )));
        }
        let clear = auth::set_cookie(app, FLOW_COOKIE, "", 0);
        return Ok(([(header::SET_COOKIE, clear)], Redirect::to(&return_to)).into_response());
    }
    let connecting = link_user.is_some();
    let (user_id, joined) = resolve(app, config, identity, link_user, &return_to).await?;
    let to = match (joined, return_to.strip_prefix("/invite/")) {
        (Some(path), _) => path,
        // If this doesn't work, the page of the invite tells why. It also asks, for
        // links from elsewhere that nobody has to know the meaning of.
        (None, Some(token)) if from_here && !connecting && app.require_open().is_ok() => {
            match invites::join(app, token, &user_id).await {
                Ok(project) => format!("/project/{project}"),
                Err(_) => return_to,
            }
        }
        _ => return_to,
    };
    let mut conn = app.db.acquire().await?;
    if let Some(is_admin) = access.admin {
        let changed =
            sqlx::query("UPDATE users SET is_admin = $1 WHERE id = $2 AND is_admin <> $1")
                .bind(is_admin as i64)
                .bind(&user_id)
                .execute(&mut *conn)
                .await?;
        if changed.rows_affected() > 0 {
            let action = match is_admin {
                true => "Became administrator because of their groups",
                false => "Is no longer administrator because of their groups",
            };
            audit::record(&mut conn, Area::Accounts, &user_id, action).await?;
        }
    }
    let clear = auth::set_cookie(app, FLOW_COOKIE, "", 0);
    if connecting {
        // Who does that is signed in already.
        return Ok((
            AppendHeaders([(header::SET_COOKIE, clear)]),
            Redirect::to(&to),
        )
            .into_response());
    }
    let session = auth::start_session(app, &mut conn, headers, &user_id).await?;
    let action = format!("Signed in with {}", config.name);
    audit::record(&mut conn, Area::SignIn, &user_id, &action).await?;
    Ok((
        AppendHeaders([(header::SET_COOKIE, session), (header::SET_COOKIE, clear)]),
        Redirect::to(&to),
    )
        .into_response())
}

/// Claims that aren't part of the standard.
#[derive(Debug, Serialize, Deserialize)]
struct OtherClaims(Map<String, Value>);

impl openidconnect::AdditionalClaims for OtherClaims {}

/// Everything an ID token says, without checking that it's genuine.
fn unverified_claims(token: &str) -> Result<Map<String, Value>> {
    let payload = token.split('.').nth(1).context("malformed ID token")?;
    let payload = payload.trim_end_matches('=');
    let payload = BASE64_URL_SAFE_NO_PAD.decode(payload);
    let claims = serde_json::from_slice(&payload.context("malformed ID token")?);
    Ok(claims.context("malformed ID token")?)
}

/// What the groups of someone give access to.
#[derive(Debug, PartialEq)]
struct Access {
    allowed: bool,
    /// Whether to make them administrator or not, if groups decide this.
    admin: Option<bool>,
}

/// Look up a claim. The name can be a path, but may also contain dots itself.
fn find_claim<'a>(claims: &'a Map<String, Value>, name: &str) -> Option<&'a Value> {
    claims.get(name).or_else(|| {
        let (first, rest) = name.split_once('.')?;
        find_claim(claims.get(first)?.as_object()?, rest)
    })
}

impl OidcConfig {
    fn access(&self, sources: &[&Map<String, Value>]) -> Access {
        if self.allowed_groups.is_empty() && self.admin_groups.is_empty() {
            return Access {
                allowed: true,
                admin: None,
            };
        }
        let mut found = sources
            .iter()
            .filter_map(|claims| find_claim(claims, &self.groups_claim))
            .peekable();
        if found.peek().is_none() {
            tracing::warn!(
                "the single sign-on provider sent no {:?} claim, so nobody is in any group",
                self.groups_claim
            );
        }
        let groups: Vec<&str> = found
            .flat_map(|claim| match claim {
                Value::Array(groups) => groups.iter().filter_map(Value::as_str).collect(),
                Value::String(group) => vec![group.as_str()],
                _ => Vec::new(),
            })
            .collect();
        let any = |names: &[String]| names.iter().any(|name| groups.contains(&name.as_str()));
        let admin = any(&self.admin_groups);
        Access {
            allowed: self.allowed_groups.is_empty() || any(&self.allowed_groups) || admin,
            admin: (!self.admin_groups.is_empty()).then_some(admin),
        }
    }
}

struct Identity {
    subject: String,
    email: Option<String>,
    email_verified: bool,
    name: Option<String>,
}

/// Find or create the account for an identity. Also returns where to go when an
/// invite was used up along the way, or when the server is new.
async fn resolve(
    app: &App,
    config: &OidcConfig,
    identity: Identity,
    link_user: Option<String>,
    return_to: &str,
) -> Result<(String, Option<String>)> {
    let mut tx = app.write().await?;
    let known: Option<(String, i64)> =
        sqlx::query_as("SELECT id, disabled FROM users WHERE oidc_subject = $1")
            .bind(&identity.subject)
            .fetch_optional(&mut *tx)
            .await?;

    if let Some(user_id) = link_user {
        if known.is_some_and(|(id, _)| id != user_id) {
            return Err(Error::conflict(
                "This identity is already connected to another account",
            ));
        }
        // Replacing it would let whoever finds a signed in device keep access.
        let replaces: Option<i64> = sqlx::query_scalar(
            "SELECT CAST(1 AS BIGINT) FROM users WHERE id = $1 AND oidc_subject <> $2",
        )
        .bind(&user_id)
        .bind(&identity.subject)
        .fetch_optional(&mut *tx)
        .await?;
        if replaces.is_some() {
            return Err(Error::conflict(
                "Your account is already connected to another identity. Disconnect that first.",
            ));
        }
        link(&mut tx, &user_id, &identity.subject).await?;
        let action = format!("Connected {}", config.name);
        audit::record(&mut tx, Area::Accounts, &user_id, &action).await?;
        tx.commit().await?;
        return Ok((user_id, None));
    }
    if let Some((id, disabled)) = known {
        if disabled != 0 {
            return Err(Error::forbidden(
                "Your account is disabled, ask your administrator for help",
            ));
        }
        return Ok((id, None));
    }

    let email = identity.email.as_deref().ok_or_else(|| {
        Error::bad("The provider didn't share your email address, ask your administrator for help")
    })?;
    let email = auth::clean_email(email)?;
    let existing: Option<(String, i64, Option<String>)> =
        sqlx::query_as("SELECT id, disabled, oidc_subject FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((id, disabled, subject)) = existing {
        // Linking on email alone would hand over accounts to whoever controls
        // the address at the provider, so it is opt-in.
        // These addresses are made up.
        let demo: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE id = $1 AND demo_until IS NOT NULL",
        )
        .bind(&id)
        .fetch_one(&mut *tx)
        .await?;
        let may_link = config.link_by_email && identity.email_verified && demo == 0;
        if !may_link || subject.is_some() {
            return Err(Error::conflict(if app.config.password_login {
                "There is already an account with your email address. Sign in with your password, then connect single sign-on in your settings."
            } else {
                "There is already an account with your email address, which isn't connected to single sign-on. Ask your administrator for help."
            }));
        }
        if disabled != 0 {
            return Err(Error::forbidden(
                "Your account is disabled, ask your administrator for help",
            ));
        }
        // Nobody checked that whoever made the account has this address. The
        // provider did for who signs in now, so only they keep access.
        auth::end_access(&mut tx, &id).await?;
        link(&mut tx, &id, &identity.subject).await?;
        let action = format!(
            "Connected {} by email address, and ended all other access",
            config.name
        );
        audit::record(&mut tx, Area::Accounts, &id, &action).await?;
        tx.commit().await?;
        return Ok((id, None));
    }

    app.require_open()?;
    let invite = match return_to.strip_prefix("/invite/") {
        Some(token) => invites::find(&mut tx, token).await.ok(),
        None => None,
    };
    let invited = invite.as_ref().is_some_and(|invite| invite.allow_signup.0);
    let setup = auth::needs_setup(&mut tx).await?;
    if !(setup || config.auto_register || app.options().open_signup || invited) {
        return Err(Error::forbidden("You need an invite to create an account"));
    }
    let name = identity
        .name
        .and_then(|name| auth::clean_text(&name, "Name", 100).ok())
        .unwrap_or_else(|| email.split('@').next().unwrap_or(&email).to_owned());
    // Unless groups decide this.
    let is_admin = setup && config.admin_groups.is_empty();
    let user = NewUser {
        email,
        name,
        password_hash: None,
        oidc_subject: Some(identity.subject),
        is_admin,
    };
    let id = auth::create_user(&mut tx, user).await?;
    if let Some(invite) = &invite {
        invites::consume(&mut tx, invite, &id).await?;
    }
    let action = format!("Created an account with {}", config.name);
    audit::record(&mut tx, Area::Accounts, &id, &action).await?;
    tx.commit().await?;
    let Some(invite) = invite else {
        return Ok((id, is_admin.then(|| "/setup".to_owned())));
    };
    let Some(project) = invite.project_id else {
        return Ok((id, Some("/".to_owned())));
    };
    app.notify_project(&project).await?;
    Ok((id, Some(format!("/project/{project}"))))
}

/// Stop signing in with the provider. Only for who can still get in without.
pub async fn disconnect(
    State(app): State<App>,
    user: User,
    Json(input): Json<Confirm>,
) -> Result<StatusCode> {
    if !user.has_password.0 || !app.config.password_login {
        return Err(Error::bad("Choose a password first, to be able to sign in"));
    }
    confirm(&app, &user, input.password).await?;
    let mut tx = app.write().await?;
    sqlx::query("UPDATE users SET oidc_subject = NULL WHERE id = $1")
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    audit::record(
        &mut tx,
        Area::Accounts,
        &user.id,
        "Disconnected single sign-on",
    )
    .await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

async fn link(conn: &mut crate::db::Conn, user_id: &str, subject: &str) -> Result<()> {
    sqlx::query("UPDATE users SET oidc_subject = $1 WHERE id = $2")
        .bind(subject)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Only accept paths on this site, to prevent open redirects.
fn local_path(to: &str) -> &str {
    let local = to.starts_with('/')
        && !to.starts_with("//")
        && to
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b'\\');
    if local { to } else { "/" }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn provider() -> OidcConfig {
        OidcConfig {
            issuer: String::new(),
            client_id: String::new(),
            client_secret: String::new(),
            name: "Login".into(),
            button: String::new(),
            auto_redirect: false,
            logout_url: None,
            scopes: Vec::new(),
            groups_claim: "groups".into(),
            allowed_groups: Vec::new(),
            admin_groups: Vec::new(),
            auto_register: true,
            link_by_email: false,
        }
    }

    fn server_config(oidc: &OidcConfig) -> crate::config::Config {
        crate::config::Config {
            listen: String::new(),
            database_url: "sqlite::memory:".into(),
            public_url: "https://todo.example.com".into(),
            open_signup: false,
            verify_email: false,
            password_login: false,
            session_days: 90,
            webhooks: crate::config::Webhooks::Admins,
            proxies: crate::config::Proxies::Private,
            backup_dir: None,
            cache_dir: None,
            metrics_token: None,
            oidc: Some(oidc.clone()),
            smtp: None,
            secret_key: None,
            sync_api: String::new(),
            demo: None,
            hide_sign_in: false,
        }
    }

    #[test]
    fn return_path_stays_on_this_site() {
        assert_eq!(local_path("/invite/abc"), "/invite/abc");
        for bad in [
            "",
            "//evil.com",
            "/\\evil.com",
            "https://evil.com",
            "/a\r\nb",
        ] {
            assert_eq!(local_path(bad), "/");
        }
    }

    #[test]
    fn groups_decide_access() {
        let access = |allowed: &[&str], admin: &[&str], claim: &str, claims: Value| {
            let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect();
            let config = OidcConfig {
                issuer: String::new(),
                client_id: String::new(),
                client_secret: String::new(),
                name: String::new(),
                button: String::new(),
                auto_redirect: false,
                logout_url: None,
                scopes: Vec::new(),
                groups_claim: claim.to_owned(),
                allowed_groups: names(allowed),
                admin_groups: names(admin),
                auto_register: true,
                link_by_email: false,
            };
            let access = config.access(&[&Map::new(), claims.as_object().unwrap()]);
            (access.allowed, access.admin)
        };
        let groups = |list: &[&str]| json!({ "groups": list });
        for (allowed, admin, claims, expected) in [
            // Without groups in the configuration nothing changes.
            (&[][..], &[][..], groups(&["a"]), (true, None)),
            (&["a", "b"], &[], groups(&["x", "b"]), (true, None)),
            (&["a"], &[], groups(&["A", "aa"]), (false, None)),
            (&["a"], &[], json!({}), (false, None)),
            (&["a"], &[], json!({ "groups": "a" }), (true, None)),
            (&["a"], &["boss"], groups(&["a"]), (true, Some(false))),
            (&["a"], &["boss"], groups(&["boss"]), (true, Some(true))),
            (&["a"], &["boss"], groups(&["x"]), (false, Some(false))),
            (&[], &["boss"], groups(&["x"]), (true, Some(false))),
            (
                &[],
                &["boss"],
                json!({ "groups": null }),
                (true, Some(false)),
            ),
        ] {
            assert_eq!(access(allowed, admin, "groups", claims), expected);
        }
        let nested = json!({ "realm": { "roles": ["a"] }, "https://x.org/roles": ["b"] });
        assert!(access(&["a"], &[], "realm.roles", nested.clone()).0);
        assert!(access(&["b"], &[], "https://x.org/roles", nested.clone()).0);
        assert!(!access(&["a"], &[], "realm.groups", nested).0);
    }

    #[tokio::test]
    async fn first_one_sets_up_the_server() {
        for (admin_groups, expected) in [(vec![], Some("/setup")), (vec!["boss".to_owned()], None)]
        {
            let oidc = OidcConfig {
                admin_groups,
                ..provider()
            };
            let app = App::new(server_config(&oidc)).await.unwrap();
            let person = |name: &str| Identity {
                subject: name.into(),
                email: Some(format!("{name}@example.com")),
                email_verified: true,
                name: Some(name.into()),
            };
            let steps = app.first_steps().await.unwrap().unwrap();
            assert!(steps.contains("https://todo.example.com"));
            assert_eq!(steps.contains("group"), expected.is_none());
            let join = async |name| {
                resolve(&app, &oidc, person(name), None, "/")
                    .await
                    .unwrap()
                    .1
            };
            assert_eq!(join("anna").await.as_deref(), expected);
            assert_eq!(join("ben").await, None);
            // Not when coming back either.
            assert_eq!(join("anna").await, None);
            assert_eq!(app.first_steps().await.unwrap(), None);
        }
    }

    #[tokio::test]
    async fn linking_by_address_ends_other_access() {
        let oidc = OidcConfig {
            link_by_email: true,
            ..provider()
        };
        let app = App::new(server_config(&oidc)).await.unwrap();
        let mut conn = app.db.acquire().await.unwrap();
        // Anyone can say that an address is theirs.
        let account = NewUser {
            email: "anna@example.com".into(),
            name: "Mallory".into(),
            password_hash: Some("hash".into()),
            oidc_subject: None,
            is_admin: false,
        };
        let id = auth::create_user(&mut conn, account).await.unwrap();
        let headers = HeaderMap::new();
        auth::start_session(&app, &mut conn, &headers, &id)
            .await
            .unwrap();
        drop(conn);
        let identity = Identity {
            subject: "anna".into(),
            email: Some("anna@example.com".into()),
            email_verified: true,
            name: None,
        };
        let (linked, _) = resolve(&app, &oidc, identity, None, "/").await.unwrap();
        assert_eq!(linked, id);
        let left: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM sessions) + (SELECT COUNT(*) FROM users WHERE password_hash IS NOT NULL)",
        )
        .fetch_one(&app.db)
        .await
        .unwrap();
        assert_eq!(left, 0);
    }
}
