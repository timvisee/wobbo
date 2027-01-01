//! Checking that email addresses are of who enters them, with a link in an email.
//! New accounts aren't there before that, so nobody can take the address of
//! someone else. Their password is chosen after opening the link, or whoever
//! asked for it would know that of an account that someone else confirms.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{self, NewUser, User, hash_token, network, random_token},
    db::{Conn, DAY_MS, now},
    error::{Error, Result},
    mail::Accent,
};

const HOUR_MS: i64 = 60 * 60_000;

#[derive(sqlx::FromRow)]
struct Waiting {
    user_id: Option<String>,
    email: String,
    name: Option<String>,
    invite: Option<String>,
}

impl App {
    /// Whether addresses have to be confirmed. That can't be done without email.
    pub fn confirms_email(&self) -> bool {
        self.options().verify_email && self.mail.enabled()
    }

    async fn mail_link(
        &self,
        email: &str,
        subject: &str,
        text: &str,
        (label, path): (&str, &str),
    ) -> Result<()> {
        let link = format!("{}{path}", self.config.public_url);
        let accent = Accent::named(&self.options().accent);
        let sent = (self.mail)
            .send(email, subject, text, Some((label, &link)), accent)
            .await;
        sent.map_err(|error| {
            tracing::warn!("failed to send a link to confirm an address: {error:#}");
            Error::Client(
                StatusCode::BAD_GATEWAY,
                "The email couldn't be sent. Check the address, or try again later".into(),
            )
        })
    }
}

/// So that nobody can flood an address, or mail a lot of them.
fn limit(app: &App, email: &str, ip: &str) -> Result<()> {
    let from = network(ip);
    app.guests
        .check(format!("confirm ip {from}"), 20, HOUR_MS)?;
    app.guests.check(format!("confirm {email}"), 4, HOUR_MS)
}

async fn store(conn: &mut Conn, waiting: &Waiting) -> Result<String> {
    let token = random_token();
    sqlx::query(
        "INSERT INTO email_confirmations (token_hash, user_id, email, name, invite, expires_at)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(hash_token(&token))
    .bind(&waiting.user_id)
    .bind(&waiting.email)
    .bind(&waiting.name)
    .bind(&waiting.invite)
    .bind(now() + DAY_MS)
    .execute(conn)
    .await?;
    Ok(token)
}

/// Mail someone a link to create an account with. The answer doesn't tell whether
/// there is one already, but the email does.
pub async fn start_account(
    app: &App,
    ip: &str,
    email: String,
    name: String,
    invite: Option<String>,
) -> Result<()> {
    limit(app, &email, ip)?;
    let server = app.options().name.clone();
    let mut tx = app.write().await?;
    let taken: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE email = $1")
        .bind(&email)
        .fetch_one(&mut *tx)
        .await?;
    if taken > 0 {
        drop(tx);
        let subject = format!("You already have an account on {server}");
        let text = format!(
            "Someone tried to create an account on {server} with your email address, but you have one already. \
             Sign in with it instead. If you forgot your password, you can get a new one there.\n\n\
             If this wasn't you, you don't have to do anything."
        );
        return app
            .mail_link(&email, &subject, &text, ("Sign in", "/"))
            .await;
    }
    let waiting = Waiting {
        user_id: None,
        email,
        name: Some(name),
        invite,
    };
    let token = store(&mut tx, &waiting).await?;
    let action = "Asked for a link to create an account";
    audit::record_other(&mut tx, Area::Accounts, "", &waiting.email, action).await?;
    tx.commit().await?;
    let subject = format!("Create your account on {server}");
    let text = format!(
        "Open this link to choose a password and finish your account on {server}. It works for a day.\n\n\
         If this wasn't you, you don't have to do anything."
    );
    let link = format!("/confirm/{token}");
    (app.mail_link(&waiting.email, &subject, &text, ("Create account", &link))).await
}

/// Mail a link to the new address of someone. Until they open it, nothing changes.
pub async fn start_change(app: &App, ip: &str, user: &User, email: String) -> Result<()> {
    limit(app, &email, ip)?;
    let mut tx = app.write().await?;
    // Only the last one counts.
    sqlx::query("DELETE FROM email_confirmations WHERE user_id = $1")
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    let waiting = Waiting {
        user_id: Some(user.id.clone()),
        email,
        name: None,
        invite: None,
    };
    let token = store(&mut tx, &waiting).await?;
    let action = format!("Asked to change their email address to {}", waiting.email);
    audit::record(&mut tx, Area::Accounts, &user.id, &action).await?;
    tx.commit().await?;
    let server = app.options().name.clone();
    let subject = format!("Confirm your email address for {server}");
    let text = format!(
        "Open this link to use this address for the account of {} on {server}. It works for a day.\n\n\
         If this wasn't you, you don't have to do anything.",
        user.name
    );
    let link = format!("/confirm/{token}");
    (app.mail_link(&waiting.email, &subject, &text, ("Confirm address", &link))).await
}

async fn find(conn: &mut Conn, token: &str) -> Result<Waiting> {
    sqlx::query_as(
        "SELECT c.user_id, c.email, COALESCE(u.name, c.name) AS name, c.invite
         FROM email_confirmations c LEFT JOIN users u ON u.id = c.user_id
         WHERE c.token_hash = $1 AND c.expires_at > $2 AND COALESCE(u.disabled, 0) = 0",
    )
    .bind(hash_token(token))
    .bind(now())
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| Error::bad("This link is invalid or has expired"))
}

/// What a link is for. That doesn't use it, as some mail servers open all links.
pub async fn show(State(app): State<App>, Path(token): Path<String>) -> Result<Json<Value>> {
    auth::require_password_login(&app)?;
    let waiting = find(&mut *app.db.acquire().await?, &token).await?;
    Ok(Json(json!({
        "email": waiting.email, "name": waiting.name, "new": waiting.user_id.is_none(),
    })))
}

#[derive(Deserialize)]
pub struct Confirm {
    token: String,
    /// Only for a new account.
    #[serde(default)]
    password: String,
}

pub async fn finish(
    State(app): State<App>,
    headers: HeaderMap,
    Json(input): Json<Confirm>,
) -> Result<Response> {
    auth::require_password_login(&app)?;
    let waiting = find(&mut *app.db.acquire().await?, &input.token).await?;
    let name = waiting.name.clone().unwrap_or_default();
    let hash = match waiting.user_id {
        None => {
            let personal = [name.as_str(), &waiting.email];
            Some(app.passwords.hash(&input.password, &personal).await?)
        }
        Some(_) => None,
    };
    let mut tx = app.write().await?;
    // Again, as it can be used twice at the same time.
    find(&mut tx, &input.token).await?;
    sqlx::query("DELETE FROM email_confirmations WHERE token_hash = $1")
        .bind(hash_token(&input.token))
        .execute(&mut *tx)
        .await?;
    if let Some(user_id) = waiting.user_id {
        let before = auth::set_email(&mut tx, &user_id, &waiting.email).await?;
        tx.commit().await?;
        app.hub.notify([user_id]);
        tell_before(&app, before, waiting.email.clone());
        return Ok(Json(json!({ "email": waiting.email })).into_response());
    }
    let (setup, invite) = auth::may_register(&app, &mut tx, waiting.invite.as_deref()).await?;
    let user = NewUser {
        email: waiting.email,
        name,
        password_hash: hash,
        oidc_subject: None,
        is_admin: setup,
    };
    let (id, result) = auth::join(&mut tx, user, invite).await?;
    let cookie = auth::start_session(&app, &mut tx, &headers, &id).await?;
    tx.commit().await?;
    if let Some(project) = &result.project_id {
        app.notify_project(project).await?;
    }
    Ok(([(header::SET_COOKIE, cookie)], Json(result)).into_response())
}

/// In case it wasn't them, who had the address before gets to know.
fn tell_before(app: &App, before: String, email: String) {
    let app = app.clone();
    tokio::spawn(async move {
        let server = app.options().name.clone();
        let subject = format!("Your email address for {server} changed");
        let text = format!(
            "Your account on {server} uses {email} from now on, instead of this address.\n\n\
             If this wasn't you, ask whoever runs {server} for help."
        );
        // That says why in the log, and there is nobody to tell.
        let _ = app
            .mail_link(&before, &subject, &text, ("Open the app", "/"))
            .await;
    });
}
