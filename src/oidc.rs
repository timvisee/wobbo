//! OpenID Connect single sign-on: authorization code flow with PKCE.

use anyhow::{Context, anyhow};
use axum::{
    extract::{Query, State},
    http::{HeaderMap, header},
    response::{AppendHeaders, IntoResponse, Redirect, Response},
};
use openidconnect::{
    AuthorizationCode, ClientId, ClientSecret, CsrfToken, IssuerUrl, Nonce, OAuth2TokenResponse,
    PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, Scope, TokenResponse,
    core::{CoreAuthenticationFlow, CoreClient, CoreProviderMetadata, CoreUserInfoClaims},
};
use serde::Deserialize;

use crate::{
    App,
    auth::{self, NewUser, User, hash_token},
    config::OidcConfig,
    db::now,
    error::{Error, Result},
    invites,
};

const FLOW_COOKIE: &str = "sso_state";
const FLOW_MINUTES: i64 = 10;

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
    /// Attach the identity to the signed in account instead of signing in.
    #[serde(default)]
    link: bool,
    /// Path to return to.
    #[serde(default)]
    to: String,
}

pub async fn start(
    State(app): State<App>,
    Query(query): Query<Start>,
    user: Result<User>,
) -> Response {
    let link_user = match (query.link, user) {
        (true, Ok(user)) => Some(user.id),
        (true, Err(error)) => return fail(error),
        (false, _) => None,
    };
    begin(&app, link_user, &query.to).await.unwrap_or_else(fail)
}

async fn begin(app: &App, link_user: Option<String>, to: &str) -> Result<Response> {
    let config = config(app)?;
    let http = http_client()?;
    let client = client!(app, config, &http);
    let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
    let (url, state, nonce) = client
        .authorize_url(
            CoreAuthenticationFlow::AuthorizationCode,
            CsrfToken::new_random,
            Nonce::new_random,
        )
        .add_scope(Scope::new("profile".into()))
        .add_scope(Scope::new("email".into()))
        .set_pkce_challenge(challenge)
        .url();

    sqlx::query("DELETE FROM oidc_flows WHERE expires_at < $1")
        .bind(now())
        .execute(&app.db)
        .await?;
    sqlx::query(
        "INSERT INTO oidc_flows (state_hash, nonce, pkce_verifier, link_user_id, return_to, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(hash_token(state.secret()))
    .bind(nonce.secret())
    .bind(verifier.secret())
    .bind(link_user)
    .bind(local_path(to))
    .bind(now() + FLOW_MINUTES * 60 * 1000)
    .execute(&app.db)
    .await?;
    let cookie = auth::set_cookie(app, FLOW_COOKIE, state.secret(), FLOW_MINUTES * 60);
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(url.as_str())).into_response())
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
    let query = serde_urlencoded::to_string([("sso_error", message)]).unwrap_or_default();
    Redirect::to(&format!("/?{query}")).into_response()
}

async fn finish(app: &App, headers: &HeaderMap, query: Callback) -> Result<Response> {
    let config = config(app)?;
    if let Some(error) = query.error {
        let reason = query.error_description.unwrap_or(error);
        return Err(Error::bad(format!("Sign in was refused: {reason}")));
    }
    let expired = || Error::bad("Signing in took too long, please try again");
    let state = query.state.ok_or_else(expired)?;
    // The cookie proves that this browser started the flow.
    if auth::cookie(headers, FLOW_COOKIE).as_deref() != Some(state.as_str()) {
        return Err(expired());
    }
    let flow: Option<(String, String, Option<String>, String)> = sqlx::query_as(
        "DELETE FROM oidc_flows WHERE state_hash = $1 AND expires_at > $2
         RETURNING nonce, pkce_verifier, link_user_id, return_to",
    )
    .bind(hash_token(&state))
    .bind(now())
    .fetch_optional(&app.db)
    .await?;
    let (nonce, verifier, link_user, return_to) = flow.ok_or_else(expired)?;

    let http = http_client()?;
    let client = client!(app, config, &http);
    let tokens = client
        .exchange_code(AuthorizationCode::new(query.code.ok_or_else(expired)?))?
        .set_pkce_verifier(PkceCodeVerifier::new(verifier))
        .request_async(&http)
        .await
        .context("failed to exchange the authorization code")?;
    let claims = tokens
        .id_token()
        .ok_or_else(|| anyhow!("the provider returned no ID token"))?
        .claims(&client.id_token_verifier(), &Nonce::new(nonce))
        .context("failed to verify the ID token")?;
    // Not all providers, Authelia among them, put the profile in the ID token.
    let info: CoreUserInfoClaims = client
        .user_info(
            tokens.access_token().clone(),
            Some(claims.subject().clone()),
        )?
        .request_async(&http)
        .await
        .context("failed to fetch user info")?;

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
    let (user_id, joined) = resolve(app, config, identity, link_user, &return_to).await?;
    let mut conn = app.db.acquire().await?;
    let session = auth::start_session(app, &mut conn, headers, &user_id).await?;
    let clear = auth::set_cookie(app, FLOW_COOKIE, "", 0);
    Ok((
        AppendHeaders([(header::SET_COOKIE, session), (header::SET_COOKIE, clear)]),
        Redirect::to(if joined { "/" } else { &return_to }),
    )
        .into_response())
}

struct Identity {
    subject: String,
    email: Option<String>,
    email_verified: bool,
    name: Option<String>,
}

/// Find or create the account for an identity. Also returns whether an invite
/// was used up along the way.
async fn resolve(
    app: &App,
    config: &OidcConfig,
    identity: Identity,
    link_user: Option<String>,
    return_to: &str,
) -> Result<(String, bool)> {
    let mut tx = app.db.begin().await?;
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
        link(&mut tx, &user_id, &identity.subject).await?;
        tx.commit().await?;
        return Ok((user_id, false));
    }
    if let Some((id, disabled)) = known {
        if disabled != 0 {
            return Err(Error::forbidden("Your account is disabled"));
        }
        return Ok((id, false));
    }

    let email = identity
        .email
        .as_deref()
        .ok_or_else(|| Error::bad("The provider did not share your email address"))?;
    let email = auth::clean_email(email)?;
    let existing: Option<(String, i64, Option<String>)> =
        sqlx::query_as("SELECT id, disabled, oidc_subject FROM users WHERE email = $1")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;
    if let Some((id, disabled, subject)) = existing {
        // Linking on email alone would hand over accounts to whoever controls
        // the address at the provider, so it is opt-in.
        if !config.link_by_email || !identity.email_verified || subject.is_some() {
            return Err(Error::conflict(
                "There already is an account with your email address. Sign in with your password, then connect single sign-on in your settings.",
            ));
        }
        if disabled != 0 {
            return Err(Error::forbidden("Your account is disabled"));
        }
        link(&mut tx, &id, &identity.subject).await?;
        tx.commit().await?;
        return Ok((id, false));
    }

    let invite = match return_to.strip_prefix("/invite/") {
        Some(token) => invites::find(&mut tx, token).await.ok(),
        None => None,
    };
    let invited = invite.as_ref().is_some_and(|invite| invite.allow_signup.0);
    let setup = auth::needs_setup(&mut tx).await?;
    if !(setup || config.auto_register || app.config.open_signup || invited) {
        return Err(Error::forbidden("You need an invite to create an account"));
    }
    let name = identity
        .name
        .and_then(|name| auth::clean_text(&name, "Name", 100).ok())
        .unwrap_or_else(|| email.split('@').next().unwrap_or(&email).to_owned());
    let user = NewUser {
        email,
        name,
        password_hash: None,
        oidc_subject: Some(identity.subject),
        is_admin: setup,
    };
    let id = auth::create_user(&mut tx, user).await?;
    if let Some(invite) = &invite {
        invites::consume(&mut tx, invite, &id).await?;
    }
    tx.commit().await?;
    let joined = invite.is_some();
    if let Some(project) = invite.and_then(|invite| invite.project_id) {
        app.notify_project(&project).await?;
    }
    Ok((id, joined))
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
    #[test]
    fn return_path_stays_on_this_site() {
        assert_eq!(super::local_path("/invite/abc"), "/invite/abc");
        for bad in [
            "",
            "//evil.com",
            "/\\evil.com",
            "https://evil.com",
            "/a\r\nb",
        ] {
            assert_eq!(super::local_path(bad), "/");
        }
    }
}
