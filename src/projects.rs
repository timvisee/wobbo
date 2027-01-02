//! Projects, their sections and members, and the combined client state.

use std::collections::BTreeMap;

use anyhow::Context;
use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{Settings, User, clean_email, clean_text, hash_token},
    db::{Conn, Flag, client_id, id_taken, now},
    demo_accounts,
    error::{Error, Result},
    labels, look, notices, problems,
    sync::twice,
    tasks, templates, waiting,
};

/// Which template a project is there to change, and how its tasks were filled in.
/// Only the apps know what is in it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Editing(Option<serde_json::Map<String, Value>>);

impl From<Option<String>> for Editing {
    fn from(text: Option<String>) -> Self {
        Self(text.and_then(|text| serde_json::from_str(&text).ok()))
    }
}

impl Editing {
    pub fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

/// Have a project only be there to change a template, or make it a normal one.
pub async fn set_editing(conn: &mut Conn, id: &str, editing: Editing) -> Result<()> {
    let text = editing.0.map(|editing| Value::Object(editing).to_string());
    if text.as_ref().is_some_and(|text| text.len() > 500_000) {
        return Err(Error::bad("This is too much for a template"));
    }
    sqlx::query("UPDATE projects SET editing = $1 WHERE id = $2")
        .bind(text)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// A project as seen by one of its members.
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Project {
    pub id: String,
    pub owner_id: String,
    pub name: String,
    pub color: String,
    #[sqlx(try_from = "i64")]
    pub is_inbox: Flag,
    #[sqlx(try_from = "i64")]
    pub archived: Flag,
    pub position: i64,
    #[sqlx(try_from = "i64")]
    pub favorite: Flag,
    pub layout: String,
    /// How to sort and group tasks, and such.
    #[sqlx(try_from = "String")]
    pub view: Settings,
    #[sqlx(try_from = "Option<String>")]
    pub look: look::Stored,
    /// Whether all members can change the name, color and look for everyone.
    #[sqlx(try_from = "i64")]
    pub members_edit: Flag,
    /// Set while it is only there to change a template. Only for its owner.
    #[sqlx(try_from = "Option<String>")]
    #[serde(skip_serializing_if = "Editing::is_none")]
    pub editing: Editing,
    /// What this member calls it. Only `load_all` shows it instead of the name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own_color: Option<String>,
    /// What it is for the others, when that is something else.
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_name: Option<String>,
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_color: Option<String>,
    /// Their own look, which can also be a plain one.
    #[sqlx(rename = "own_look", try_from = "Option<String>")]
    #[serde(skip)]
    pub personal_look: look::Stored,
    /// Whether `look` is only for this member, and `shared_look` for the others.
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub own_look: bool,
    #[sqlx(skip)]
    #[serde(skip_serializing_if = "look::Stored::is_plain")]
    pub shared_look: look::Stored,
}

impl Project {
    /// The way that this member wants to see it.
    pub fn personal(mut self) -> Self {
        if let Some(name) = self.own_name.clone() {
            self.shared_name = Some(std::mem::replace(&mut self.name, name));
        }
        if let Some(color) = self.own_color.clone() {
            self.shared_color = Some(std::mem::replace(&mut self.color, color));
        }
        if let Some(look) = self.personal_look.chosen() {
            self.own_look = true;
            self.shared_look = std::mem::replace(&mut self.look, look);
        }
        self
    }
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Section {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub position: i64,
    /// Leaves it and its tasks out, like an archived project.
    #[sqlx(try_from = "i64")]
    pub archived: Flag,
}

const SELECT_PROJECT: &str =
    "SELECT p.id, p.owner_id, p.name, p.color, p.is_inbox, p.archived, p.look,
        p.members_edit, CASE WHEN p.owner_id = $1 THEN p.editing END AS editing, m.own_name, m.own_color, m.own_look, m.position, m.favorite, m.layout, m.view
     FROM projects p JOIN project_members m ON m.project_id = p.id AND m.user_id = $1";

/// Load a project, or fail as if it doesn't exist when the user has no access.
pub async fn require_member(conn: &mut Conn, user_id: &str, project_id: &str) -> Result<Project> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT_PROJECT} WHERE p.id = $2"
    )))
    .bind(user_id)
    .bind(project_id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(Error::not_found)
}

/// All projects of a user, with their own names, colors and looks.
pub async fn load_all(conn: &mut Conn, user_id: &str) -> Result<Vec<Project>> {
    let projects = load_shared(conn, user_id).await?;
    Ok(projects.into_iter().map(Project::personal).collect())
}

/// The same, as everyone in them sees them.
pub async fn load_shared(conn: &mut Conn, user_id: &str) -> Result<Vec<Project>> {
    let sql = format!("{SELECT_PROJECT} ORDER BY m.position");
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(user_id)
        .fetch_all(conn)
        .await?)
}

pub async fn inbox_id(conn: &mut Conn, user_id: &str) -> Result<String> {
    let sql = "SELECT id FROM projects WHERE owner_id = $1 AND is_inbox = 1";
    Ok(sqlx::query_scalar(sql)
        .bind(user_id)
        .fetch_one(conn)
        .await?)
}

pub async fn require_owner(conn: &mut Conn, user_id: &str, project_id: &str) -> Result<Project> {
    let project = require_member(conn, user_id, project_id).await?;
    if project.owner_id != user_id {
        return Err(Error::forbidden(
            "Only the owner of this project can do this",
        ));
    }
    Ok(project)
}

/// For the name, color and look that everyone sees.
pub async fn require_editor(conn: &mut Conn, user_id: &str, project_id: &str) -> Result<Project> {
    let project = require_member(&mut *conn, user_id, project_id).await?;
    if project.members_edit.0 && !project.is_inbox.0 {
        return Ok(project);
    }
    require_owner(conn, user_id, project_id).await
}

pub async fn insert(
    conn: &mut Conn,
    id: String,
    owner_id: &str,
    name: &str,
    color: &str,
    layout: &str,
    is_inbox: bool,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO projects (id, owner_id, name, color, is_inbox, archived, created_at)
         VALUES ($1, $2, $3, $4, $5, 0, $6)",
    )
    .bind(&id)
    .bind(owner_id)
    .bind(name)
    .bind(color)
    .bind(is_inbox as i64)
    .bind(now())
    .execute(&mut *conn)
    .await?;
    add_member(&mut *conn, &id, owner_id).await?;
    crate::sync::there::project_added(&mut *conn, owner_id).await?;
    set_layout(conn, &id, owner_id, layout).await
}

async fn set_layout(conn: &mut Conn, project_id: &str, user_id: &str, layout: &str) -> Result<()> {
    if !matches!(layout, "list" | "board") {
        return Err(Error::bad("Unknown layout"));
    }
    sqlx::query("UPDATE project_members SET layout = $1 WHERE project_id = $2 AND user_id = $3")
        .bind(layout)
        .bind(project_id)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub async fn add_member(conn: &mut Conn, project_id: &str, user_id: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO project_members (project_id, user_id, position, favorite, layout)
         SELECT $1, $2, COALESCE(MAX(position), 0) + 1, 0, 'list'
         FROM project_members WHERE user_id = $2
         ON CONFLICT (project_id, user_id) DO NOTHING",
    )
    .bind(project_id)
    .bind(user_id)
    .execute(&mut *conn)
    .await?;
    sqlx::query("DELETE FROM left_projects WHERE project_id = $1 AND user_id = $2")
        .bind(project_id)
        .bind(user_id)
        .execute(conn)
        .await?;
    Ok(())
}

pub fn clean_color(color: &str) -> Result<&str> {
    let valid = (1..=20).contains(&color.len()) && color.bytes().all(|b| b.is_ascii_lowercase());
    valid
        .then_some(color)
        .ok_or_else(|| Error::bad("Unknown color"))
}

#[derive(Serialize)]
pub struct Everything {
    user: User,
    projects: Vec<Project>,
    sections: Vec<Section>,
    /// Sorted, as the same has to give the same text.
    members: BTreeMap<String, Vec<Value>>,
    tasks: Vec<tasks::Task>,
    labels: Vec<labels::Label>,
    templates: Vec<templates::Template>,
    server: Value,
    /// The task or project of each unread notification.
    unread: Vec<String>,
    /// Projects that are the same as one of someone else.
    doubles: Vec<twice::Double>,
    /// Completed tasks that others have a link to.
    mentioned: Vec<tasks::Mentioned>,
    /// Open tasks that others wait for, which this user can't see.
    waits_elsewhere: Vec<String>,
}

/// Everything the client needs to render, apart from completed tasks and
/// comments. The client filters and sorts locally, which keeps it fast.
pub async fn everything(app: &App, user: User) -> Result<Everything> {
    let mut server = app.options().public();
    server["mail"] = (app.mail.enabled() && !user.is_without_mail(app)).into();
    let mut tx = app.db.begin().await?;
    if user.is_admin.0 {
        server["problems"] = problems::describe(&mut tx).await?;
    }
    let projects = load_all(&mut tx, &user.id).await?;
    let sections: Vec<Section> = sqlx::query_as(
        "SELECT s.id, s.project_id, s.name, s.position, s.archived FROM sections s
         JOIN project_members m ON m.project_id = s.project_id AND m.user_id = $1
         ORDER BY s.position",
    )
    .bind(&user.id)
    .fetch_all(&mut *tx)
    .await?;
    let members: Vec<(String, String, String, String, i64)> = sqlx::query_as(
        "SELECT o.project_id, u.id, u.name, u.email, u.disabled FROM project_members m
         JOIN project_members o ON o.project_id = m.project_id
         JOIN users u ON u.id = o.user_id
         WHERE m.user_id = $1 ORDER BY u.name",
    )
    .bind(&user.id)
    .fetch_all(&mut *tx)
    .await?;
    let tasks = tasks::load_open(&mut tx, &user.id).await?;
    let waits_elsewhere = waiting::elsewhere(&mut tx, &tasks).await?;
    let mentioned = tasks::mentioned(&mut tx, &user.id, &tasks).await?;
    let labels = labels::load(&mut tx, &user.id).await?;
    let templates = templates::load(&mut tx, &user.id).await?;
    let unread = notices::unread(&mut tx, &user.id).await?;
    let doubles = twice::find_doubles(&mut tx, &user.id).await?;
    tx.commit().await?;

    let mut by_project: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (project_id, id, name, email, disabled) in members {
        let mut member = json!({ "id": id, "name": name, "email": email });
        // Most of them aren't.
        if disabled != 0 {
            member["disabled"] = json!(true);
        }
        by_project.entry(project_id).or_default().push(member);
    }
    Ok(Everything {
        user,
        projects,
        sections,
        members: by_project,
        tasks,
        labels,
        templates,
        server,
        unread,
        doubles,
        mentioned,
        waits_elsewhere,
    })
}

/// The client asks for this a lot, and often nothing changed since. The answer
/// is empty if it mentions the tag of what it has already.
pub async fn state(State(app): State<App>, user: User, headers: HeaderMap) -> Result<Response> {
    let everything = everything(&app, user).await?;
    let text = serde_json::to_string(&everything).context("the state is valid JSON")?;
    // A proxy that compresses may add the first part by itself.
    let tag = format!("W/\"{}\"", hash_token(&text));
    let known = headers.get(header::IF_NONE_MATCH);
    if known.is_some_and(|known| known.as_bytes() == tag.as_bytes()) {
        return Ok((StatusCode::NOT_MODIFIED, [(header::ETAG, tag)]).into_response());
    }
    let json = "application/json".to_owned();
    Ok(([(header::CONTENT_TYPE, json), (header::ETAG, tag)], text).into_response())
}

#[derive(Deserialize)]
pub struct CreateProject {
    pub id: Option<String>,
    pub name: String,
    pub color: String,
    pub layout: String,
    pub look: Option<look::Look>,
    #[serde(default)]
    pub editing: Editing,
}

pub async fn create(
    State(app): State<App>,
    user: User,
    Json(input): Json<CreateProject>,
) -> Result<Json<Value>> {
    let name = clean_text(&input.name, "Name", 120)?;
    let color = clean_color(&input.color)?;
    let mut tx = app.write().await?;
    let id = client_id(input.id)?;
    if id_taken(&mut tx, "projects", &id).await? {
        require_member(&mut tx, &user.id, &id).await?;
        return Ok(Json(json!({ "id": id })));
    }
    app.require_room_for_project(&mut tx, &user.id).await?;
    insert(
        &mut tx,
        id.clone(),
        &user.id,
        &name,
        color,
        &input.layout,
        false,
    )
    .await?;
    look::copy(&mut tx, &id, input.look).await?;
    set_editing(&mut tx, &id, input.editing).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(Json(json!({ "id": id })))
}

#[derive(Deserialize)]
pub struct UpdateProject {
    // Shared, for the owner to change, or for everyone when the owner allows it.
    pub name: Option<String>,
    pub color: Option<String>,
    // Only for the owner.
    pub archived: Option<bool>,
    pub members_edit: Option<bool>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    pub editing: Option<Option<Editing>>,
    // Personal. Null is the same as for everyone.
    #[serde(default, deserialize_with = "tasks::nullable")]
    pub own_name: Option<Option<String>>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    pub own_color: Option<Option<String>>,
    pub favorite: Option<bool>,
    pub layout: Option<String>,
    pub view: Option<serde_json::Map<String, Value>>,
}

pub async fn update(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<UpdateProject>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let project = require_member(&mut tx, &user.id, &id).await?;
    let for_owner = input.archived.is_some() || input.members_edit.is_some();
    if input.name.is_some() || input.color.is_some() || for_owner {
        if for_owner {
            require_owner(&mut tx, &user.id, &id).await?;
        } else {
            require_editor(&mut tx, &user.id, &id).await?;
        }
        if project.is_inbox.0 {
            return Err(Error::bad("Your inbox can't be changed"));
        }
        let name = match input.name {
            Some(name) => clean_text(&name, "Name", 120)?,
            None => project.name,
        };
        let color = input.color.unwrap_or(project.color);
        sqlx::query(
            "UPDATE projects SET name = $1, color = $2, archived = $3, members_edit = $4
             WHERE id = $5",
        )
        .bind(name)
        .bind(clean_color(&color)?)
        .bind(input.archived.unwrap_or(project.archived.0) as i64)
        .bind(input.members_edit.unwrap_or(project.members_edit.0) as i64)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(editing) = input.editing {
        require_owner(&mut tx, &user.id, &id).await?;
        set_editing(&mut tx, &id, editing.unwrap_or_default()).await?;
    }
    if input.own_name.is_some() || input.own_color.is_some() {
        if project.is_inbox.0 {
            return Err(Error::bad("Your inbox can't be changed"));
        }
        let name = match input.own_name {
            Some(Some(name)) => Some(clean_text(&name, "Name", 120)?),
            Some(None) => None,
            None => project.own_name,
        };
        let color = input.own_color.unwrap_or(project.own_color);
        sqlx::query(
            "UPDATE project_members SET own_name = $1, own_color = $2
             WHERE project_id = $3 AND user_id = $4",
        )
        .bind(name)
        .bind(color.as_deref().map(clean_color).transpose()?)
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(favorite) = input.favorite {
        sqlx::query(
            "UPDATE project_members SET favorite = $1 WHERE project_id = $2 AND user_id = $3",
        )
        .bind(favorite as i64)
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    }
    if let Some(layout) = input.layout {
        set_layout(&mut tx, &id, &user.id, &layout).await?;
    }
    if let Some(view) = input.view {
        let view = Value::Object(view).to_string();
        if view.len() > 1000 {
            return Err(Error::bad("Too many settings"));
        }
        sqlx::query("UPDATE project_members SET view = $1 WHERE project_id = $2 AND user_id = $3")
            .bind(view)
            .bind(&id)
            .bind(&user.id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    app.notify_project(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    if require_owner(&mut tx, &user.id, &id).await?.is_inbox.0 {
        return Err(Error::bad("Your inbox can't be deleted"));
    }
    let members = member_ids(&mut tx, &id).await?;
    sqlx::query("DELETE FROM projects WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    audit::record(&mut tx, Area::Data, &user.id, "Deleted a project").await?;
    tx.commit().await?;
    app.hub.notify(members);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Order {
    ids: Vec<String>,
}

impl Order {
    /// Others have to wait while these are saved.
    fn check(&self) -> Result<()> {
        if self.ids.len() > 10_000 {
            return Err(Error::bad("This is too much to order at once"));
        }
        Ok(())
    }
}

pub async fn reorder(
    State(app): State<App>,
    user: User,
    Json(input): Json<Order>,
) -> Result<StatusCode> {
    input.check()?;
    let mut tx = app.write().await?;
    for (position, id) in input.ids.iter().enumerate() {
        sqlx::query(
            "UPDATE project_members SET position = $1 WHERE project_id = $2 AND user_id = $3",
        )
        .bind(position as i64)
        .bind(id)
        .bind(&user.id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

pub async fn member_ids(conn: &mut Conn, project_id: &str) -> Result<Vec<String>> {
    Ok(
        sqlx::query_scalar("SELECT user_id FROM project_members WHERE project_id = $1")
            .bind(project_id)
            .fetch_all(conn)
            .await?,
    )
}

/// Those who can sign in.
pub async fn active_member_ids(conn: &mut Conn, project_id: &str) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT m.user_id FROM project_members m JOIN users u ON u.id = m.user_id
         WHERE m.project_id = $1 AND u.disabled = 0",
    )
    .bind(project_id)
    .fetch_all(conn)
    .await?)
}

#[derive(Deserialize)]
pub struct Share {
    email: String,
}

/// Give someone who already has an account access to a project.
pub async fn share(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<Share>,
) -> Result<StatusCode> {
    let email = clean_email(&input.email)?;
    let mut tx = app.write().await?;
    if require_owner(&mut tx, &user.id, &id).await?.is_inbox.0 {
        return Err(Error::bad("Your inbox can't be shared"));
    }
    let other: Option<String> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = $1 AND disabled = 0")
            .bind(&email)
            .fetch_optional(&mut *tx)
            .await?;
    let unknown = || {
        Error::bad("There is no account with this email address. Create an invite link instead.")
    };
    let other = other.ok_or_else(unknown)?;
    if !demo_accounts::may_share(&app, &mut tx, &user, &other).await? {
        return Err(unknown());
    }
    let members: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM project_members WHERE project_id = $1 AND user_id = $2",
    )
    .bind(&id)
    .bind(&other)
    .fetch_one(&mut *tx)
    .await?;
    if members > 0 {
        return Err(Error::bad(if other == user.id {
            "You are in this project already"
        } else {
            "They are in this project already"
        }));
    }
    add_member(&mut tx, &id, &other).await?;
    crate::notify::about_project(&app, &mut tx, "added", &id, &other, &user).await?;
    let action = format!("Shared a project with {email}");
    audit::record(&mut tx, Area::Sharing, &user.id, &action).await?;
    tx.commit().await?;
    app.notify_project(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct NewOwner {
    user_id: String,
}

/// Make another member the owner. The previous one stays in the project.
pub async fn pass_on(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<NewOwner>,
) -> Result<StatusCode> {
    let other = input.user_id;
    let mut tx = app.write().await?;
    if require_owner(&mut tx, &user.id, &id).await?.is_inbox.0 {
        return Err(Error::bad("Your inbox is always yours"));
    }
    if other == user.id {
        return Err(Error::bad("You are the owner already"));
    }
    let email: Option<String> = sqlx::query_scalar(
        "SELECT u.email FROM users u JOIN project_members m ON m.user_id = u.id
         WHERE m.project_id = $1 AND u.id = $2 AND u.disabled = 0",
    )
    .bind(&id)
    .bind(&other)
    .fetch_optional(&mut *tx)
    .await?;
    let email = email.ok_or_else(|| {
        Error::bad("Only someone in this project who can sign in can become the owner")
    })?;
    if !app.has_room_for_project(&mut tx, &other).await? {
        return Err(Error::bad(
            "They have as many projects as they can have on this server",
        ));
    }
    sqlx::query("UPDATE projects SET owner_id = $1, editing = NULL, passed_on = 1 WHERE id = $2")
        .bind(&other)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    // Links are worth as much as what their creator can do, so these would stop working.
    sqlx::query("UPDATE guest_links SET created_by = $1 WHERE project_id = $2")
        .bind(&other)
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    // Never let in more people than the previous owner could.
    sqlx::query(
        "UPDATE invites SET created_by = $1, allow_signup = CASE WHEN $2 = 1 THEN allow_signup
            ELSE CAST(0 AS BIGINT) END WHERE project_id = $3",
    )
    .bind(&other)
    .bind(user.is_admin.0 as i64)
    .bind(&id)
    .execute(&mut *tx)
    .await?;
    crate::notify::about_project(&app, &mut tx, "owner", &id, &other, &user).await?;
    let action = format!("Made {email} the owner of a project");
    audit::record(&mut tx, Area::Sharing, &user.id, &action).await?;
    tx.commit().await?;
    app.notify_project(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remove a member. Members can remove themselves to leave.
pub async fn unshare(
    State(app): State<App>,
    user: User,
    Path((id, member_id)): Path<(String, String)>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let project = if member_id == user.id {
        require_member(&mut tx, &user.id, &id).await?
    } else {
        require_owner(&mut tx, &user.id, &id).await?
    };
    if member_id == project.owner_id {
        return Err(Error::bad("The owner can't leave their project"));
    }
    let action = if member_id == user.id {
        "Left a project".to_owned()
    } else {
        let email: Option<String> = sqlx::query_scalar("SELECT email FROM users WHERE id = $1")
            .bind(&member_id)
            .fetch_optional(&mut *tx)
            .await?;
        format!("Removed {} from a project", email.unwrap_or_default())
    };
    audit::record(&mut tx, Area::Sharing, &user.id, &action).await?;
    crate::turns::leave(&mut tx, &id, &member_id).await?;
    look::forget(&mut tx, &id, &member_id).await?;
    crate::notify::forget_project(&mut tx, &id, &member_id).await?;
    sqlx::query("DELETE FROM project_members WHERE project_id = $1 AND user_id = $2")
        .bind(&id)
        .bind(&member_id)
        .execute(&mut *tx)
        .await?;
    // Syncing doesn't bring them back.
    sqlx::query(
        "INSERT INTO left_projects (project_id, user_id) VALUES ($1, $2)
         ON CONFLICT (project_id, user_id) DO NOTHING",
    )
    .bind(&id)
    .bind(&member_id)
    .execute(&mut *tx)
    .await?;
    if member_id != user.id {
        // They could join again with the link that they used.
        sqlx::query("DELETE FROM invites WHERE project_id = $1 AND uses > 0")
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("UPDATE tasks SET assignee_id = NULL WHERE project_id = $1 AND assignee_id = $2")
        .bind(&id)
        .bind(&member_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.hub.notify([member_id]);
    app.notify_project(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct SectionInput {
    /// Only used when creating a section, see `client_id`.
    pub id: Option<String>,
    pub name: String,
}

/// Add a section at the end. Returns its ID.
pub async fn insert_section(
    conn: &mut Conn,
    id: String,
    project_id: &str,
    name: &str,
) -> Result<String> {
    sqlx::query(
        "INSERT INTO sections (id, project_id, name, position)
         SELECT $1, $2, $3, COALESCE(MAX(position), 0) + 1 FROM sections WHERE project_id = $2",
    )
    .bind(&id)
    .bind(project_id)
    .bind(name)
    .execute(conn)
    .await?;
    Ok(id)
}

pub async fn create_section(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
    Json(input): Json<SectionInput>,
) -> Result<Json<Value>> {
    let name = clean_text(&input.name, "Name", 120)?;
    let mut tx = app.write().await?;
    require_member(&mut tx, &user.id, &project_id).await?;
    let id = client_id(input.id)?;
    if id_taken(&mut tx, "sections", &id).await? {
        return Ok(Json(json!({ "id": id })));
    }
    let id = insert_section(&mut tx, id, &project_id, &name).await?;
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(Json(json!({ "id": id })))
}

async fn section_project(conn: &mut Conn, user_id: &str, section_id: &str) -> Result<String> {
    sqlx::query_scalar(
        "SELECT s.project_id FROM sections s
         JOIN project_members m ON m.project_id = s.project_id AND m.user_id = $1
         WHERE s.id = $2",
    )
    .bind(user_id)
    .bind(section_id)
    .fetch_optional(conn)
    .await?
    .ok_or_else(Error::not_found)
}

#[derive(Deserialize)]
pub struct UpdateSection {
    pub name: Option<String>,
    pub archived: Option<bool>,
}

pub async fn update_section(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<UpdateSection>,
) -> Result<StatusCode> {
    let name = input.name.map(|name| clean_text(&name, "Name", 120));
    let name = name.transpose()?;
    let mut tx = app.write().await?;
    let project_id = section_project(&mut tx, &user.id, &id).await?;
    if let Some(name) = name {
        sqlx::query("UPDATE sections SET name = $1 WHERE id = $2")
            .bind(name)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(archived) = input.archived {
        sqlx::query("UPDATE sections SET archived = $1 WHERE id = $2")
            .bind(archived as i64)
            .bind(&id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Delete a section, moving the tasks in it to the trash.
pub async fn delete_section(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let project_id = section_project(&mut tx, &user.id, &id).await?;
    tasks::delete_in_section(&mut tx, &user.id, &id).await?;
    sqlx::query("DELETE FROM sections WHERE id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn reorder_sections(
    State(app): State<App>,
    user: User,
    Path(project_id): Path<String>,
    Json(input): Json<Order>,
) -> Result<StatusCode> {
    input.check()?;
    let mut tx = app.write().await?;
    require_member(&mut tx, &user.id, &project_id).await?;
    for (position, id) in input.ids.iter().enumerate() {
        sqlx::query("UPDATE sections SET position = $1 WHERE id = $2 AND project_id = $3")
            .bind(position as i64)
            .bind(id)
            .bind(&project_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    app.notify_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
