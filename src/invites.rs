//! Links to create an account, join a project, or both.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{Admin, User, clean_email, random_token},
    db::{Conn, DAY_MS, Flag, now},
    error::{Error, Result},
    notices, projects,
};

/// Unless chosen otherwise.
const INVITE_DAYS: i64 = 7;
const MAX_DAYS: i64 = 366;
const MAX_USES: i64 = 1000;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Invite {
    pub token: String,
    pub created_by: String,
    pub project_id: Option<String>,
    #[sqlx(try_from = "i64")]
    pub allow_signup: Flag,
    pub expires_at: i64,
    pub max_uses: i64,
    pub uses: i64,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct NewInvite {
    expires_at: Option<i64>,
    max_uses: Option<i64>,
    /// Mail the link to this address.
    email: Option<String>,
}

pub async fn find(conn: &mut Conn, token: &str) -> Result<Invite> {
    // Invites are worth as much as the access that their creator has now.
    sqlx::query_as(
        "SELECT i.token, i.created_by, i.project_id, i.expires_at, i.max_uses, i.uses,
             CASE WHEN u.is_admin = 1 THEN i.allow_signup ELSE CAST(0 AS BIGINT) END AS allow_signup
         FROM invites i JOIN users u ON u.id = i.created_by AND u.disabled = 0
         WHERE i.token = $1 AND i.expires_at > $2 AND i.uses < i.max_uses",
    )
    .bind(token)
    .bind(now())
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| {
        Error::Client(
            StatusCode::NOT_FOUND,
            "This invite was already used or has expired".into(),
        )
    })
}

/// Use an invite, adding the user to its project if it has one.
pub async fn consume(conn: &mut Conn, invite: &Invite, user_id: &str) -> Result<()> {
    // Checks again, as others may be using it at the same time.
    let used =
        sqlx::query("UPDATE invites SET uses = uses + 1 WHERE token = $1 AND uses < max_uses")
            .bind(&invite.token)
            .execute(&mut *conn)
            .await?;
    if used.rows_affected() == 0 {
        return Err(Error::bad("This invite was already used"));
    }
    if let Some(project_id) = &invite.project_id {
        projects::add_member(conn, project_id, user_id).await?;
        notices::joined(conn, project_id, user_id).await?;
    }
    Ok(())
}

/// So that nobody can use the server to bother others.
const MAX_MAILED_PER_HOUR: u32 = 30;

/// Check what someone asks for, and return the address to mail the link to.
fn mail_to(app: &App, user: &User, input: &NewInvite) -> Result<Option<String>> {
    let email = input.email.as_deref().unwrap_or_default().trim();
    if email.is_empty() {
        return Ok(None);
    }
    if user.is_without_mail(app) {
        user.require_no_demo()?;
    }
    if !app.mail.enabled() {
        return Err(Error::bad("Email isn't set up on this server"));
    }
    let email = clean_email(email)?;
    let key = format!("mail invite {}", user.id);
    app.guests.check(key, MAX_MAILED_PER_HOUR, 60 * 60 * 1000)?;
    Ok(Some(email))
}

/// Returns why it couldn't be sent, as the link itself works anyway.
async fn mail(
    app: &App,
    user: &User,
    project: Option<&str>,
    to: Option<String>,
    invite: &mut Value,
) {
    let Some(to) = to else { return };
    let name = app.options().name.clone();
    let place = match project {
        Some(project) => format!("“{project}” on {name}"),
        None => name,
    };
    let text = match project {
        Some(_) => "Join to work on its tasks together.",
        None => "Create your account to get started.",
    };
    let token = invite["token"].as_str().unwrap_or_default();
    let link = format!("{}/invite/{token}", app.config.public_url);
    let subject = format!("{} invited you to {place}", user.name);
    let accent = crate::mail::Accent::named(&app.options().accent);
    let button = Some(("Join", &*link));
    let sent = app.mail.send(&to, &subject, text, button, accent);
    if let Err(error) = sent.await {
        tracing::warn!("failed to mail an invite: {error:#}");
        // Only administrators get to know about the mail server.
        invite["mail_error"] = match user.is_admin.0 {
            true => error.to_string().into(),
            false => "The mail server didn't accept it".into(),
        };
    }
}

async fn create(
    conn: &mut Conn,
    user: &User,
    project_id: Option<&str>,
    input: NewInvite,
    mail_to: Option<&str>,
) -> Result<Value> {
    let expires_at = input.expires_at.unwrap_or(now() + INVITE_DAYS * DAY_MS);
    if expires_at <= now() {
        return Err(Error::bad("Choose a time in the future"));
    }
    if expires_at > now() + MAX_DAYS * DAY_MS {
        return Err(Error::bad("Invites can last a year at most"));
    }
    let max_uses = input.max_uses.unwrap_or(1);
    if !(1..=MAX_USES).contains(&max_uses) {
        return Err(Error::bad(format!(
            "Invites can be used 1 to {MAX_USES} times"
        )));
    }
    sqlx::query("DELETE FROM invites WHERE expires_at < $1 OR uses >= max_uses")
        .bind(now())
        .execute(&mut *conn)
        .await?;
    let token = random_token();
    // Only admins decide who gets an account. Links by others still work for
    // people who already have one.
    sqlx::query(
        "INSERT INTO invites (token, created_by, project_id, allow_signup, expires_at, max_uses)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(&token)
    .bind(&user.id)
    .bind(project_id)
    .bind(user.is_admin.0 as i64)
    .bind(expires_at)
    .bind(max_uses)
    .execute(&mut *conn)
    .await?;
    let action = format!(
        "Created an invite for {}, to use {}{}",
        project_id.map_or("an account", |_| "a project"),
        match max_uses {
            1 => "once".to_owned(),
            count => format!("{count} times"),
        },
        mail_to.map_or_else(String::new, |email| format!(", for {email}")),
    );
    audit::record(conn, Area::Sharing, &user.id, &action).await?;
    Ok(json!({ "token": token }))
}

pub async fn create_account(
    State(app): State<App>,
    admin: Admin,
    input: Option<Json<NewInvite>>,
) -> Result<Json<Value>> {
    let Json(input) = input.unwrap_or_default();
    let to = mail_to(&app, &admin.0, &input)?;
    let mut conn = app.db.acquire().await?;
    let mut invite = create(&mut conn, &admin.0, None, input, to.as_deref()).await?;
    drop(conn);
    mail(&app, &admin.0, None, to, &mut invite).await;
    Ok(Json(invite))
}

pub async fn create_for_project(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
    input: Option<Json<NewInvite>>,
) -> Result<Json<Value>> {
    let mut tx = app.write().await?;
    let project = projects::require_owner(&mut tx, &user.id, &project_id).await?;
    if project.is_inbox.0 {
        return Err(Error::bad("Your inbox can't be shared"));
    }
    let Json(input) = input.unwrap_or_default();
    let to = mail_to(&app, &user, &input)?;
    let mut invite = create(&mut tx, &user, Some(&project_id), input, to.as_deref()).await?;
    tx.commit().await?;
    mail(&app, &user, Some(&project.name), to, &mut invite).await;
    Ok(Json(invite))
}

const OPEN: &str = "SELECT * FROM invites WHERE expires_at > $1 AND uses < max_uses";

/// The open invites for just an account.
pub async fn list_account(State(app): State<App>, _admin: Admin) -> Result<Json<Vec<Invite>>> {
    let invites = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{OPEN} AND project_id IS NULL ORDER BY expires_at, token"
    )))
    .bind(now())
    .fetch_all(&app.db)
    .await?;
    Ok(Json(invites))
}

pub async fn list_for_project(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
) -> Result<Json<Vec<Invite>>> {
    let mut conn = app.db.acquire().await?;
    projects::require_owner(&mut conn, &user.id, &project_id).await?;
    let invites = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{OPEN} AND project_id = $2 ORDER BY expires_at, token"
    )))
    .bind(now())
    .bind(&project_id)
    .fetch_all(&mut *conn)
    .await?;
    Ok(Json(invites))
}

/// Of who made it, and of its project.
async fn load_names(conn: &mut Conn, token: &str) -> Result<(String, Option<String>)> {
    let names = sqlx::query_as(
        "SELECT u.name, p.name FROM invites i JOIN users u ON u.id = i.created_by
         LEFT JOIN projects p ON p.id = i.project_id WHERE i.token = $1",
    );
    Ok(names.bind(token).fetch_one(conn).await?)
}

/// The same for an invite that still works.
pub async fn names(app: &App, token: &str) -> Result<(String, Option<String>)> {
    let mut conn = app.db.acquire().await?;
    find(&mut conn, token).await?;
    load_names(&mut conn, token).await
}

/// Public details shown on the invite page.
pub async fn show(State(app): State<App>, Path(token): Path<String>) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let invite = find(&mut conn, &token).await?;
    let (inviter, project) = load_names(&mut conn, &token).await?;
    Ok(Json(json!({
        "inviter": inviter,
        "project": project,
        "allow_signup": invite.allow_signup.0 || app.options().open_signup,
    })))
}

/// Join the project of an invite with an existing account.
pub async fn accept(
    State(app): State<App>,
    user: User,
    Path(token): Path<String>,
) -> Result<Json<Value>> {
    let project_id = join(&app, &token, &user.id).await?;
    Ok(Json(json!({ "project_id": project_id })))
}

/// Add someone who has an account to the project of an invite. Returns which.
pub async fn join(app: &App, token: &str, user_id: &str) -> Result<String> {
    let mut tx = app.write().await?;
    let invite = find(&mut tx, token).await?;
    let Some(project_id) = invite.project_id.clone() else {
        return Err(Error::bad("You already have an account"));
    };
    // Don't waste the link when the user is a member already.
    if projects::require_member(&mut tx, user_id, &project_id)
        .await
        .is_err()
    {
        consume(&mut tx, &invite, user_id).await?;
        let action = "Joined a project with an invite";
        audit::record(&mut tx, Area::Sharing, user_id, action).await?;
    }
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(project_id)
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(token): Path<String>,
) -> Result<StatusCode> {
    let mut conn = app.db.acquire().await?;
    let done = sqlx::query("DELETE FROM invites WHERE token = $1 AND (created_by = $2 OR $3 = 1)")
        .bind(token)
        .bind(&user.id)
        .bind(user.is_admin.0 as i64)
        .execute(&mut *conn)
        .await?;
    if done.rows_affected() > 0 {
        audit::record(&mut conn, Area::Sharing, &user.id, "Revoked an invite").await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
