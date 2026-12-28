//! Single-use links to create an account, join a project, or both.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    App,
    auth::{Admin, User, random_token},
    db::{Conn, DAY_MS, Flag, now},
    error::{Error, Result},
    projects,
};

const INVITE_DAYS: i64 = 7;

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Invite {
    pub token: String,
    pub created_by: String,
    pub project_id: Option<String>,
    #[sqlx(try_from = "i64")]
    pub allow_signup: Flag,
    pub expires_at: i64,
}

pub async fn find(conn: &mut Conn, token: &str) -> Result<Invite> {
    sqlx::query_as("SELECT * FROM invites WHERE token = $1 AND expires_at > $2")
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

/// Use up an invite, adding the user to its project if it has one.
pub async fn consume(conn: &mut Conn, invite: &Invite, user_id: &str) -> Result<()> {
    let used = sqlx::query("DELETE FROM invites WHERE token = $1")
        .bind(&invite.token)
        .execute(&mut *conn)
        .await?;
    if used.rows_affected() == 0 {
        return Err(Error::bad("This invite was already used"));
    }
    if let Some(project_id) = &invite.project_id {
        projects::add_member(conn, project_id, user_id).await?;
    }
    Ok(())
}

async fn create(conn: &mut Conn, user: &User, project_id: Option<&str>) -> Result<Json<Value>> {
    sqlx::query("DELETE FROM invites WHERE expires_at < $1")
        .bind(now())
        .execute(&mut *conn)
        .await?;
    let token = random_token();
    // Only admins decide who gets an account. Links by others still work for
    // people who already have one.
    sqlx::query(
        "INSERT INTO invites (token, created_by, project_id, allow_signup, expires_at)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(&token)
    .bind(&user.id)
    .bind(project_id)
    .bind(user.is_admin.0 as i64)
    .bind(now() + INVITE_DAYS * DAY_MS)
    .execute(conn)
    .await?;
    Ok(Json(json!({ "token": token })))
}

pub async fn create_account(State(app): State<App>, admin: Admin) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    create(&mut conn, &admin.0, None).await
}

pub async fn create_for_project(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let project = projects::require_owner(&mut tx, &user.id, &project_id).await?;
    if project.is_inbox.0 {
        return Err(Error::bad("Your inbox can't be shared"));
    }
    let invite = create(&mut tx, &user, Some(&project_id)).await?;
    tx.commit().await?;
    Ok(invite)
}

/// Public details shown on the invite page.
pub async fn show(State(app): State<App>, Path(token): Path<String>) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let invite = find(&mut conn, &token).await?;
    let (inviter, project): (String, Option<String>) = sqlx::query_as(
        "SELECT u.name, p.name FROM invites i JOIN users u ON u.id = i.created_by
         LEFT JOIN projects p ON p.id = i.project_id WHERE i.token = $1",
    )
    .bind(&token)
    .fetch_one(&mut *conn)
    .await?;
    Ok(Json(json!({
        "inviter": inviter,
        "project": project,
        "allow_signup": invite.allow_signup.0 || app.config.open_signup,
    })))
}

/// Join the project of an invite with an existing account.
pub async fn accept(
    State(app): State<App>,
    user: User,
    Path(token): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let invite = find(&mut tx, &token).await?;
    let Some(project_id) = invite.project_id.clone() else {
        return Err(Error::bad("You already have an account"));
    };
    // Don't waste the link when the user is a member already.
    if projects::require_member(&mut tx, &user.id, &project_id)
        .await
        .is_err()
    {
        consume(&mut tx, &invite, &user.id).await?;
    }
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(Json(json!({ "project_id": project_id })))
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(token): Path<String>,
) -> Result<StatusCode> {
    sqlx::query("DELETE FROM invites WHERE token = $1 AND (created_by = $2 OR $3 = 1)")
        .bind(token)
        .bind(user.id)
        .bind(user.is_admin.0 as i64)
        .execute(&app.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
