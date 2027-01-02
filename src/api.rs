//! The public API, version 1. Described by `docs/openapi.json`, which the tests
//! compare with actual responses.
//!
//! Others build on this, so what exists may not change. Adding endpoints,
//! optional parameters and response fields is fine, anything else needs a new
//! version. That's why it has types of its own, apart from those that the web
//! interface uses.

use std::collections::BTreeSet;

use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::{FromRequestParts, Path, Query, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{Next, from_fn, from_fn_with_state, map_response},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App, activity,
    auth::{clean_text, hash_token},
    changes,
    db::{DAY_MS, client_id, id_taken, now},
    error::{Error, Result},
    keys::{self, Access, Key},
    labels, options,
    projects::{self, Project},
    quickadd::{self, Named, Parsed},
    tasks::{self, Complete, PageFilter, Reopen, Task, TaskInput, nullable},
};

const SPEC: &str = include_str!("../docs/openapi.json");
const MAX_PAGE: usize = 200;

pub fn router(app: &App) -> Router<App> {
    Router::new()
        .route("/openapi.json", get(spec))
        .route("/key", get(key))
        .route("/projects", get(list_projects).post(create_project))
        .route(
            "/projects/{id}",
            get(show_project)
                .patch(update_project)
                .delete(delete_project),
        )
        .route("/projects/{id}/members", get(list_members))
        .route("/activity", get(list_activity))
        .route("/sections", get(list_sections).post(create_section))
        .route(
            "/sections/{id}",
            get(show_section)
                .patch(update_section)
                .delete(delete_section),
        )
        .route("/labels", get(list_labels))
        .route("/labels/{name}", patch(update_label).delete(delete_label))
        .route("/tasks", get(list_tasks).post(create_task))
        .route(
            "/tasks/{id}",
            get(show_task).patch(update_task).delete(delete_task),
        )
        .route("/tasks/{id}/complete", post(complete_task))
        .route("/tasks/{id}/reopen", post(reopen_task))
        .route(
            "/tasks/{id}/comments",
            get(list_comments).post(create_comment),
        )
        .route(
            "/comments/{id}",
            patch(update_comment).delete(delete_comment),
        )
        .fallback(async || Error::not_found())
        .layer(from_fn_with_state(app.clone(), just_once))
        .layer(from_fn_with_state(
            app.clone(),
            options::during_maintenance_api,
        ))
        .layer(map_response(format_error))
        .layer(from_fn(keys::show_quota))
}

/// How long to wait for a request that is still being handled, before assuming
/// that it never finished.
const HANDLING_MS: i64 = 60_000;
/// The same as for requests without a key.
const MAX_BODY: usize = 2 * 1024 * 1024;

/// Handle a request with an `Idempotency-Key` once, and give the same answer when
/// it's sent again. Failures don't count, so those can be tried again.
async fn just_once(State(app): State<App>, request: Request, next: Next) -> Result<Response> {
    const HEADER: &str = "idempotency-key";
    if request.method() != Method::POST || !request.headers().contains_key(HEADER) {
        return Ok(next.run(request).await);
    }
    let (mut parts, body) = request.into_parts();
    let name = parts.headers[HEADER].to_str().unwrap_or_default().trim();
    if name.is_empty() || name.len() > 255 {
        return Err(Error::bad(
            "An Idempotency-Key has 1 to 255 plain characters",
        ));
    }
    let name = hash_token(name);
    let key = Key::from_request_parts(&mut parts, &app).await?;
    let body = to_bytes(body, MAX_BODY).await.map_err(|_| {
        let status = StatusCode::PAYLOAD_TOO_LARGE;
        Error::Client(status, "This request is too large".into())
    })?;
    let mut all = format!("{}\n", parts.uri).into_bytes();
    all.extend_from_slice(&body);
    let hash = hash_token(&String::from_utf8_lossy(&all));

    let started = now();
    let mut tx = app.write().await?;
    let known: Option<(String, Option<i64>, Option<String>, i64)> = sqlx::query_as(
        "SELECT request, status, response, created_at FROM api_requests
         WHERE key_id = $1 AND name = $2 AND created_at > $3",
    )
    .bind(&key.id)
    .bind(&name)
    .bind(started - DAY_MS)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((request, status, response, at)) = known {
        if request != hash {
            return Err(Error::conflict(
                "This Idempotency-Key was used for a different request",
            ));
        }
        if let (Some(status), Some(response)) = (status, response) {
            let status = StatusCode::from_u16(status as u16)?;
            let headers = [
                (header::CONTENT_TYPE.as_str(), "application/json"),
                ("idempotency-replayed", "true"),
            ];
            return Ok((status, headers, response).into_response());
        }
        if at > started - HANDLING_MS {
            return Err(Error::conflict("This request is still being handled"));
        }
    }
    sqlx::query(
        "INSERT INTO api_requests (key_id, name, request, created_at) VALUES ($1, $2, $3, $4)
         ON CONFLICT (key_id, name) DO UPDATE SET
             request = $3, status = NULL, response = NULL, created_at = $4",
    )
    .bind(&key.id)
    .bind(&name)
    .bind(&hash)
    .bind(started)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;

    // On its own, as it would stop halfway when the client disconnects. That's
    // just when the answer is needed.
    let handle = async move {
        let response = next.run(Request::from_parts(parts, Body::from(body))).await;
        let (parts, body) = response.into_parts();
        let body = to_bytes(body, usize::MAX).await?;
        if parts.status.is_success() {
            sqlx::query(
                "UPDATE api_requests SET status = $1, response = $2
                 WHERE key_id = $3 AND name = $4 AND created_at = $5",
            )
            .bind(i64::from(parts.status.as_u16()))
            .bind(String::from_utf8_lossy(&body).into_owned())
        } else {
            sqlx::query(
                "DELETE FROM api_requests WHERE CAST($1 AS BIGINT) > 0 AND CAST($2 AS TEXT) = ''
                 AND key_id = $3 AND name = $4 AND created_at = $5",
            )
            .bind(1_i64)
            .bind(String::new())
        }
        .bind(&key.id)
        .bind(&name)
        .bind(started)
        .execute(&app.db)
        .await?;
        Ok(Response::from_parts(parts, Body::from(body)))
    };
    tokio::spawn(changes::keep_actor(handle)).await?
}

async fn spec() -> impl IntoResponse {
    let headers = [
        (header::CONTENT_TYPE, "application/json"),
        // Public, so tools on other websites can show it.
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
    ];
    (headers, SPEC)
}

/// Give all errors the same format, including those by the framework.
async fn format_error(response: Response) -> Response {
    let code = match response.status() {
        status if status.is_success() => return response,
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => "invalid_request",
        StatusCode::UNAUTHORIZED => "unauthorized",
        StatusCode::FORBIDDEN => "forbidden",
        StatusCode::NOT_FOUND => "not_found",
        StatusCode::METHOD_NOT_ALLOWED => "method_not_allowed",
        StatusCode::CONFLICT => "conflict",
        StatusCode::PAYLOAD_TOO_LARGE => "too_large",
        StatusCode::UNSUPPORTED_MEDIA_TYPE => "unsupported_media_type",
        StatusCode::TOO_MANY_REQUESTS => "too_many_requests",
        StatusCode::SERVICE_UNAVAILABLE => "unavailable",
        _ => "internal_error",
    };
    let (mut parts, body) = response.into_parts();
    let body = to_bytes(body, 64 * 1024).await.unwrap_or_default();
    let message = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|body| Some(body["error"].as_str()?.to_owned()))
        .unwrap_or_else(|| String::from_utf8_lossy(&body).into_owned());
    let message = match message.as_str() {
        "" => parts.status.canonical_reason().unwrap_or("Failed"),
        message => message,
    };
    let body = json!({ "error": { "code": code, "message": message } }).to_string();
    if parts.status == StatusCode::UNPROCESSABLE_ENTITY {
        parts.status = StatusCode::BAD_REQUEST;
    }
    if parts.status == StatusCode::UNAUTHORIZED {
        let scheme = HeaderValue::from_static("Bearer");
        parts.headers.insert(header::WWW_AUTHENTICATE, scheme);
    }
    parts.headers.remove(header::CONTENT_LENGTH);
    let json = HeaderValue::from_static("application/json");
    parts.headers.insert(header::CONTENT_TYPE, json);
    Response::from_parts(parts, Body::from(body))
}

pub fn timestamp(at: i64) -> String {
    DateTime::<Utc>::from_timestamp_millis(at)
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// A page of a list. All lists have this format, also those that are complete.
#[derive(Serialize)]
struct Page<T> {
    items: Vec<T>,
    next_cursor: Option<String>,
}

impl<T> From<Vec<T>> for Page<T> {
    fn from(items: Vec<T>) -> Self {
        Self {
            items,
            next_cursor: None,
        }
    }
}

type Items<T> = Result<Json<Page<T>>>;

async fn key(key: Key) -> Json<Value> {
    Json(json!({
        "name": key.name,
        "access": key.access,
        "project_ids": key.projects,
        "expires_at": key.expires_at.map(timestamp),
    }))
}

// Projects.

#[derive(Serialize)]
struct ProjectOut {
    id: String,
    name: String,
    color: String,
    layout: String,
    is_inbox: bool,
    archived: bool,
    favorite: bool,
    owner_id: String,
}

impl From<Project> for ProjectOut {
    fn from(project: Project) -> Self {
        Self {
            id: project.id,
            name: project.name,
            color: project.color,
            layout: project.layout,
            is_inbox: project.is_inbox.0,
            archived: project.archived.0,
            favorite: project.favorite.0,
            owner_id: project.owner_id,
        }
    }
}

async fn list_projects(State(app): State<App>, key: Key) -> Items<ProjectOut> {
    key.require_read()?;
    let mut conn = app.db.acquire().await?;
    let projects = projects::load_shared(&mut conn, &key.user.id).await?;
    let allowed = projects
        .into_iter()
        .filter(|project| key.allows(&project.id));
    Ok(Json(allowed.map(Into::into).collect::<Vec<_>>().into()))
}

/// Check that the key and its user have access to a project.
async fn find_project(app: &App, key: &Key, id: &str) -> Result<Project> {
    key.require_project(id)?;
    let mut conn = app.db.acquire().await?;
    projects::require_member(&mut conn, &key.user.id, id).await
}

async fn show_project(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<Json<ProjectOut>> {
    key.require_read()?;
    Ok(Json(find_project(&app, &key, &id).await?.into()))
}

pub(crate) const COLORS: [&str; 10] = [
    "gray", "red", "orange", "yellow", "green", "teal", "blue", "purple", "pink", "brown",
];

fn check_color(color: &str) -> Result<()> {
    if !COLORS.contains(&color) {
        return Err(Error::bad("Unknown color"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewProject {
    name: String,
    color: Option<String>,
    layout: Option<String>,
}

async fn create_project(
    State(app): State<App>,
    key: Key,
    Json(input): Json<NewProject>,
) -> Result<impl IntoResponse> {
    key.require_write()?;
    if key.projects.is_some() {
        return Err(Error::forbidden("This key is limited to certain projects"));
    }
    let color = input.color.unwrap_or_else(|| "gray".into());
    check_color(&color)?;
    let project = projects::CreateProject {
        id: None,
        name: input.name,
        color,
        layout: input.layout.unwrap_or_else(|| "list".into()),
        look: None,
        editing: Default::default(),
    };
    let Json(created) =
        projects::create(State(app.clone()), key.user.clone(), Json(project)).await?;
    let id = created["id"].as_str().unwrap_or_default();
    let project: ProjectOut = find_project(&app, &key, id).await?.into();
    Ok((StatusCode::CREATED, Json(project)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectChanges {
    name: Option<String>,
    color: Option<String>,
    archived: Option<bool>,
    favorite: Option<bool>,
    layout: Option<String>,
}

async fn update_project(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    Json(input): Json<ProjectChanges>,
) -> Result<Json<ProjectOut>> {
    key.require_write()?;
    find_project(&app, &key, &id).await?;
    if let Some(color) = &input.color {
        check_color(color)?;
    }
    let input = projects::UpdateProject {
        editing: None,
        name: input.name,
        color: input.color,
        archived: input.archived,
        favorite: input.favorite,
        layout: input.layout,
        view: None,
        members_edit: None,
        own_name: None,
        own_color: None,
    };
    let (user, path) = (key.user.clone(), Path(id.clone()));
    projects::update(State(app.clone()), user, path, Json(input)).await?;
    Ok(Json(find_project(&app, &key, &id).await?.into()))
}

async fn delete_project(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    key.require_write()?;
    // There is no way back, so a script can't do this by a single mistake.
    if !find_project(&app, &key, &id).await?.archived.0 {
        return Err(Error::conflict("Archive the project before you delete it"));
    }
    projects::delete(State(app), key.user, Path(id)).await
}

#[derive(Serialize)]
struct MemberOut {
    id: String,
    name: String,
}

async fn list_members(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Items<MemberOut> {
    key.require_read()?;
    find_project(&app, &key, &id).await?;
    let members: Vec<(String, String)> = sqlx::query_as(
        "SELECT u.id, u.name FROM project_members m JOIN users u ON u.id = m.user_id
         WHERE m.project_id = $1 ORDER BY u.name, u.id",
    )
    .bind(&id)
    .fetch_all(&app.db)
    .await?;
    let members = members.into_iter().map(|(id, name)| MemberOut { id, name });
    Ok(Json(members.collect::<Vec<_>>().into()))
}

// Sections.

#[derive(Serialize, sqlx::FromRow)]
struct SectionOut {
    id: String,
    project_id: String,
    name: String,
    #[sqlx(try_from = "i64")]
    archived: crate::db::Flag,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionFilter {
    project_id: String,
}

async fn list_sections(
    State(app): State<App>,
    key: Key,
    Query(filter): Query<SectionFilter>,
) -> Items<SectionOut> {
    key.require_read()?;
    find_project(&app, &key, &filter.project_id).await?;
    let sections: Vec<SectionOut> = sqlx::query_as(
        "SELECT id, project_id, name, archived FROM sections WHERE project_id = $1 ORDER BY position, id",
    )
    .bind(&filter.project_id)
    .fetch_all(&app.db)
    .await?;
    Ok(Json(sections.into()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewSection {
    project_id: String,
    name: String,
}

async fn create_section(
    State(app): State<App>,
    key: Key,
    Json(input): Json<NewSection>,
) -> Result<impl IntoResponse> {
    key.require_write()?;
    key.require_project(&input.project_id)?;
    let section = projects::SectionInput {
        id: None,
        name: input.name.clone(),
    };
    let project = Path(input.project_id.clone());
    let Json(created) =
        projects::create_section(State(app), key.user.clone(), project, Json(section)).await?;
    let section = SectionOut {
        id: created["id"].as_str().unwrap_or_default().to_owned(),
        project_id: input.project_id,
        name: input.name.trim().to_owned(),
        archived: crate::db::Flag(false),
    };
    Ok((StatusCode::CREATED, Json(section)))
}

/// Load a section that the key has access to.
async fn find_section(app: &App, key: &Key, id: &str) -> Result<SectionOut> {
    let section: Option<SectionOut> = sqlx::query_as(
        "SELECT s.id, s.project_id, s.name, s.archived FROM sections s
         JOIN project_members m ON m.project_id = s.project_id AND m.user_id = $1
         WHERE s.id = $2",
    )
    .bind(&key.user.id)
    .bind(id)
    .fetch_optional(&app.db)
    .await?;
    let section = section.ok_or_else(Error::not_found)?;
    key.require_project(&section.project_id)?;
    Ok(section)
}

async fn show_section(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<Json<SectionOut>> {
    key.require_read()?;
    Ok(Json(find_section(&app, &key, &id).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionChanges {
    name: Option<String>,
    archived: Option<bool>,
}

async fn update_section(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    Json(input): Json<SectionChanges>,
) -> Result<Json<SectionOut>> {
    key.require_write()?;
    find_section(&app, &key, &id).await?;
    let input = projects::UpdateSection {
        name: input.name,
        archived: input.archived,
    };
    let (user, path) = (key.user.clone(), Path(id.clone()));
    projects::update_section(State(app.clone()), user, path, Json(input)).await?;
    Ok(Json(find_section(&app, &key, &id).await?))
}

async fn delete_section(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    key.require_write()?;
    find_section(&app, &key, &id).await?;
    projects::delete_section(State(app), key.user, Path(id)).await
}

// Labels.

#[derive(Serialize)]
struct LabelOut {
    name: String,
    color: String,
    favorite: bool,
}

/// Labels on tasks that the key has access to. With access to everything, those
/// that aren't used but have a color as well.
async fn load_labels(app: &App, key: &Key) -> Result<Vec<LabelOut>> {
    let mut tx = app.db.begin().await?;
    let settings = labels::load(&mut tx, &key.user.id).await?;
    let used: Vec<(String, String)> = sqlx::query_as(
        "SELECT DISTINCT l.name, t.project_id FROM task_labels l
         JOIN tasks t ON t.id = l.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1",
    )
    .bind(&key.user.id)
    .fetch_all(&mut *tx)
    .await?;
    let used = used.into_iter().filter(|(_, project)| key.allows(project));
    let mut names: BTreeSet<String> = used.map(|(name, _)| name).collect();
    if key.projects.is_none() {
        names.extend(settings.iter().map(|label| label.name.clone()));
    }
    let labels = names.into_iter().map(|name| {
        let known = settings.iter().find(|label| label.name == name);
        LabelOut {
            color: known.map_or_else(|| "gray".into(), |label| label.color.clone()),
            favorite: known.is_some_and(|label| label.favorite.0),
            name,
        }
    });
    Ok(labels.collect())
}

async fn list_labels(State(app): State<App>, key: Key) -> Items<LabelOut> {
    key.require_read()?;
    Ok(Json(load_labels(&app, &key).await?.into()))
}

/// Find a label to change. That is for all projects at once.
async fn find_label(app: &App, key: &Key, name: &str) -> Result<LabelOut> {
    key.require_write()?;
    if key.projects.is_some() {
        return Err(Error::forbidden("This key is limited to certain projects"));
    }
    let labels = load_labels(app, key).await?;
    let found = labels.into_iter().find(|label| label.name == name);
    found.ok_or_else(Error::not_found)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelChanges {
    name: Option<String>,
    color: Option<String>,
    favorite: Option<bool>,
}

async fn update_label(
    State(app): State<App>,
    key: Key,
    Path(name): Path<String>,
    Json(input): Json<LabelChanges>,
) -> Result<Json<LabelOut>> {
    let label = find_label(&app, &key, &name).await?;
    if let Some(color) = &input.color {
        check_color(color)?;
    }
    let new_name = match &input.name {
        Some(name) => tasks::clean_label(name)?,
        None => name.clone(),
    };
    let input = labels::SaveLabel {
        name: new_name.clone(),
        previous: Some(name),
        color: input.color.unwrap_or(label.color),
        favorite: input.favorite.unwrap_or(label.favorite),
    };
    labels::save(State(app.clone()), key.user.clone(), Json(input)).await?;
    Ok(Json(find_label(&app, &key, &new_name).await?))
}

async fn delete_label(
    State(app): State<App>,
    key: Key,
    Path(name): Path<String>,
) -> Result<StatusCode> {
    find_label(&app, &key, &name).await?;
    labels::delete(State(app), key.user, Json(labels::DeleteLabel { name })).await
}

// Tasks.

#[derive(Serialize)]
pub struct TaskOut {
    id: String,
    project_id: String,
    section_id: Option<String>,
    parent_id: Option<String>,
    content: String,
    description: String,
    priority: i64,
    labels: Vec<String>,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<String>,
    assignee_id: Option<String>,
    turns: Vec<String>,
    created_by: Option<String>,
    guest_name: Option<String>,
    comment_count: i64,
    created_at: String,
    completed_at: Option<String>,
    last_completed_at: Option<String>,
    wait_until: Option<String>,
    waits_for: Option<String>,
    url: String,
}

impl TaskOut {
    pub fn new(app: &App, task: Task) -> Self {
        Self {
            url: format!("{}/today?task={}", app.config.public_url, task.id),
            id: task.id,
            project_id: task.project_id,
            section_id: task.section_id,
            parent_id: task.parent_id,
            content: task.content,
            description: task.description,
            priority: task.priority,
            labels: task.labels.into_iter().collect(),
            due_date: task.due_date,
            due_time: task.due_time,
            recurrence: task.recurrence,
            assignee_id: task.assignee_id,
            turns: task.turns.0,
            created_by: task.created_by,
            guest_name: task.guest_name,
            comment_count: task.comment_count,
            created_at: timestamp(task.created_at),
            completed_at: task.completed_at.map(timestamp),
            last_completed_at: task.last_done_at.map(timestamp),
            wait_until: task.wait_until,
            waits_for: task.waits_for,
        }
    }
}

/// Load a task that the key has access to.
async fn find_task(app: &App, key: &Key, id: &str) -> Result<Task> {
    let mut conn = app.db.acquire().await?;
    let task = tasks::find(&mut conn, &key.user.id, id).await?;
    key.require_project(&task.project_id)?;
    Ok(task)
}

async fn respond(app: &App, key: &Key, id: &str) -> Result<Json<TaskOut>> {
    Ok(Json(TaskOut::new(app, find_task(app, key, id).await?)))
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TaskFilter {
    project_id: Option<String>,
    section_id: Option<String>,
    parent_id: Option<String>,
    label: Option<String>,
    due_from: Option<String>,
    due_to: Option<String>,
    completed: bool,
    search: Option<String>,
    /// Can also be `me` or `none`.
    assignee_id: Option<String>,
    priority: Option<i64>,
    order: tasks::Order,
    limit: Option<usize>,
    cursor: Option<String>,
}

async fn list_tasks(
    State(app): State<App>,
    key: Key,
    Query(filter): Query<TaskFilter>,
) -> Items<TaskOut> {
    key.require_read()?;
    let limit = filter.limit.unwrap_or(50);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(Error::bad(format!("limit must be from 1 to {MAX_PAGE}")));
    }
    if filter.priority.is_some_and(|p| !(1..=4).contains(&p)) {
        return Err(Error::bad("priority must be from 1 to 4"));
    }
    for date in [&filter.due_from, &filter.due_to].into_iter().flatten() {
        tasks::parse_date(date)?;
    }
    if let Some(project_id) = &filter.project_id {
        find_project(&app, &key, project_id).await?;
    }
    let projects = match filter.project_id {
        Some(id) => Some(BTreeSet::from([id])),
        None => key.projects.clone(),
    };
    let page = PageFilter {
        projects,
        section_id: filter.section_id,
        parent_id: filter.parent_id,
        label: filter.label,
        due_from: filter.due_from,
        due_to: filter.due_to,
        completed: filter.completed,
        search: (filter.search)
            .map(|text| text.trim().to_owned())
            .filter(|text| !text.is_empty()),
        assignee_id: filter.assignee_id.map(|id| match id.as_str() {
            "me" => key.user.id.clone(),
            "none" => String::new(),
            _ => id,
        }),
        priority: filter.priority,
        order: filter.order,
        after: filter.cursor,
        // One more, to know whether there is a next page.
        limit: limit + 1,
    };
    let mut tx = app.db.begin().await?;
    let mut tasks = tasks::load_page(&mut tx, &key.user.id, page).await?;
    tx.commit().await?;
    let more = tasks.len() > limit;
    tasks.truncate(limit);
    let last = tasks.last().filter(|_| more);
    let next_cursor = last.map(|task| filter.order.place(task));
    let items = tasks.into_iter().map(|task| TaskOut::new(&app, task));
    Ok(Json(Page {
        items: items.collect(),
        next_cursor,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActivityFilter {
    project_id: Option<String>,
    task_id: Option<String>,
    limit: Option<usize>,
    cursor: Option<String>,
}

#[derive(Serialize)]
struct ActivityOut {
    id: String,
    kind: String,
    time: String,
    user: Option<activity::Person>,
    project_id: String,
    task_id: Option<String>,
    content: String,
    changes: serde_json::Map<String, Value>,
}

async fn list_activity(
    State(app): State<App>,
    key: Key,
    Query(filter): Query<ActivityFilter>,
) -> Items<ActivityOut> {
    key.require_read()?;
    let limit = filter.limit.unwrap_or(50);
    if !(1..=MAX_PAGE).contains(&limit) {
        return Err(Error::bad(format!("limit must be from 1 to {MAX_PAGE}")));
    }
    if let Some(project_id) = &filter.project_id {
        find_project(&app, &key, project_id).await?;
    }
    let filter = activity::Filter {
        projects: key.projects.clone(),
        project_id: filter.project_id,
        task_id: filter.task_id,
        user_id: None,
        cursor: filter.cursor,
        limit,
    };
    let mut tx = app.db.begin().await?;
    let page = activity::load(&mut tx, &key.user.id, filter).await?;
    let items = page.items.into_iter().map(|entry| ActivityOut {
        id: entry.id,
        kind: entry.kind,
        time: timestamp(entry.at),
        user: entry.user,
        project_id: entry.project_id,
        task_id: entry.task_id,
        content: entry.content,
        changes: entry.changes,
    });
    Ok(Json(Page {
        items: items.collect(),
        next_cursor: page.next_cursor,
    }))
}

async fn show_task(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<Json<TaskOut>> {
    key.require_read()?;
    respond(&app, &key, &id).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewTask {
    id: Option<String>,
    /// Recognizes dates and such, unlike a title.
    content: Option<String>,
    title: Option<String>,
    description: Option<String>,
    priority: Option<i64>,
    project_id: Option<String>,
    section_id: Option<String>,
    parent_id: Option<String>,
    labels: Option<Vec<String>>,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<String>,
    assignee_id: Option<String>,
    turns: Option<Vec<String>>,
    wait_until: Option<String>,
    waits_for: Option<String>,
}

/// Find what is mentioned in the text of a new task. Fields that were given win,
/// what the text says about those is left in place.
async fn recognize(
    app: &App,
    key: &Key,
    input: &NewTask,
    text: &str,
    project_id: Option<&str>,
) -> Result<Parsed> {
    let settings = &key.user.settings;
    let now = settings.now();
    let mut context = quickadd::Context {
        today: now.date(),
        now: now.time(),
        schedule: input.due_date.is_none(),
        priority: input.priority.is_none(),
        wait: input.wait_until.is_none() && settings.has("waiting"),
        flexible: settings.has("chores"),
        projects: Vec::new(),
        sections: Vec::new(),
        people: Vec::new(),
        project_id: project_id.unwrap_or_default().to_owned(),
    };
    // Would tell keys that can only add which names exist.
    if key.access != Access::Add {
        let mut conn = app.db.acquire().await?;
        let mut projects = projects::load_all(&mut conn, &key.user.id).await?;
        projects.retain(|project| key.allows(&project.id));
        let fixed = [&input.project_id, &input.section_id, &input.parent_id];
        if fixed.iter().all(|id| id.is_none()) {
            let open = projects.iter().filter(|project| !project.archived.0);
            context.projects = open
                .map(|project| Named {
                    id: project.id.clone(),
                    names: vec![project.name.clone()],
                    project_id: String::new(),
                })
                .collect();
        }
        let allowed = |id: &String| projects.iter().any(|project| project.id == *id);
        if input.section_id.is_none() && input.parent_id.is_none() {
            let sections: Vec<SectionOut> = sqlx::query_as(
                "SELECT s.id, s.project_id, s.name, s.archived FROM sections s
                 JOIN project_members m ON m.project_id = s.project_id
                 WHERE m.user_id = $1 AND s.archived = 0 ORDER BY s.position, s.id",
            )
            .bind(&key.user.id)
            .fetch_all(&mut *conn)
            .await?;
            let sections = sections.into_iter().filter(|s| allowed(&s.project_id));
            context.sections = sections
                .map(|section| Named {
                    id: section.id,
                    names: vec![section.name],
                    project_id: section.project_id,
                })
                .collect();
        }
        if input.assignee_id.is_none() {
            let people: Vec<(String, String, String, String)> = sqlx::query_as(
                "SELECT u.id, u.name, u.email, p.project_id FROM project_members m
                 JOIN project_members p ON p.project_id = m.project_id
                 JOIN users u ON u.id = p.user_id
                 WHERE m.user_id = $1 ORDER BY u.name, u.id",
            )
            .bind(&key.user.id)
            .fetch_all(&mut *conn)
            .await?;
            let people = people.into_iter().filter(|person| allowed(&person.3));
            context.people = people
                .map(|(id, name, email, project_id)| {
                    let first = name.split(' ').next().unwrap_or_default().to_owned();
                    Named {
                        id,
                        names: vec![name, first, email],
                        project_id,
                    }
                })
                .collect();
        }
    }
    let parsed = quickadd::parse(text, &context);
    // Rather a task called "Tomorrow" than none.
    if parsed.content.is_empty() {
        return Ok(Parsed {
            content: text.to_owned(),
            ..Default::default()
        });
    }
    Ok(parsed)
}

async fn create_task(
    State(app): State<App>,
    key: Key,
    Json(input): Json<NewTask>,
) -> Result<impl IntoResponse> {
    if key.access == Access::Read {
        key.require_write()?;
    }
    if input.due_date.is_none() && (input.due_time.is_some() || input.recurrence.is_some()) {
        return Err(Error::bad("due_time and recurrence need a due_date"));
    }
    if input.waits_for.is_some() && key.access == Access::Add {
        return Err(Error::forbidden(
            "This key can't refer to a task that exists",
        ));
    }
    if let Some(other) = &input.waits_for {
        find_task(&app, &key, other).await?;
    }
    let id = client_id(input.id.clone())?;
    let mut conn = app.db.acquire().await?;
    // Says nothing about the task, as it may not be visible.
    if id_taken(&mut conn, "tasks", &id).await? || id_taken(&mut conn, "deleted_tasks", &id).await?
    {
        return Err(Error::conflict("A task with this ID exists already"));
    }
    // Where it goes, unless the text says otherwise.
    let project_id = if let Some(parent_id) = &input.parent_id {
        if key.access == Access::Add {
            return Err(Error::forbidden(
                "This key can't refer to a task that exists",
            ));
        }
        let parent = tasks::find(&mut conn, &key.user.id, parent_id).await?;
        if (input.project_id.as_ref()).is_some_and(|id| *id != parent.project_id) {
            return Err(Error::bad("The parent task is in another project"));
        }
        Some(parent.project_id)
    } else if let Some(id) = &input.project_id {
        Some(id.clone())
    } else {
        let inbox = projects::inbox_id(&mut conn, &key.user.id).await?;
        match &key.projects {
            Some(ids) if !ids.contains(&inbox) => {
                ids.iter().next().filter(|_| ids.len() == 1).cloned()
            }
            _ => Some(inbox),
        }
    };
    drop(conn);
    if let Some(id) = &project_id {
        key.require_project(id)?;
    }
    let parsed = match (&input.content, &input.title) {
        (Some(_), Some(_)) => {
            return Err(Error::bad("Use either content or title, not both"));
        }
        (None, None) => return Err(Error::bad("A task needs content or a title")),
        (Some(text), None) => {
            let text = clean_text(text, "Content", tasks::MAX_CONTENT)?;
            recognize(&app, &key, &input, &text, project_id.as_deref()).await?
        }
        (None, Some(title)) => Parsed {
            content: clean_text(title, "Title", tasks::MAX_CONTENT)?,
            ..Default::default()
        },
    };
    let project_id = parsed
        .project_id
        .or(project_id)
        .ok_or_else(|| Error::bad("This key needs a project_id"))?;
    let mut labels = input.labels.unwrap_or_default();
    labels.extend(parsed.labels);
    let due_date = parsed.due_date.map(|date| date.to_string());
    let wait_until = parsed.wait_until.map(|date| date.to_string());
    let due_time = parsed.due_time.map(|time| time.format("%H:%M").to_string());
    let input = TaskInput {
        id: Some(id),
        at: None,
        content: Some(parsed.content),
        description: input.description,
        priority: input.priority.or(parsed.priority),
        project_id: Some(project_id),
        section_id: input.section_id.or(parsed.section_id).map(Some),
        parent_id: input.parent_id.map(Some),
        due_date: input.due_date.or(due_date).map(Some),
        due_time: input.due_time.or(due_time).map(Some),
        recurrence: input.recurrence.or(parsed.recurrence).map(Some),
        assignee_id: input.assignee_id.or(parsed.assignee_id).map(Some),
        turns: input.turns,
        labels: Some(labels),
        wait_until: input.wait_until.or(wait_until).map(Some),
        waits_for: input.waits_for.map(Some),
    };
    let Json(task) = tasks::create(State(app.clone()), key.user, Json(input)).await?;
    Ok((StatusCode::CREATED, Json(TaskOut::new(&app, task))))
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TaskChanges {
    content: Option<String>,
    description: Option<String>,
    priority: Option<i64>,
    project_id: Option<String>,
    #[serde(deserialize_with = "nullable")]
    section_id: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    parent_id: Option<Option<String>>,
    labels: Option<Vec<String>>,
    #[serde(deserialize_with = "nullable")]
    due_date: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    due_time: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    recurrence: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    assignee_id: Option<Option<String>>,
    turns: Option<Vec<String>>,
    #[serde(deserialize_with = "nullable")]
    wait_until: Option<Option<String>>,
    #[serde(deserialize_with = "nullable")]
    waits_for: Option<Option<String>>,
}

async fn update_task(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    Json(input): Json<TaskChanges>,
) -> Result<Json<TaskOut>> {
    key.require_write()?;
    find_task(&app, &key, &id).await?;
    if let Some(project_id) = &input.project_id {
        key.require_project(project_id)?;
    }
    if let Some(Some(parent_id)) = &input.parent_id {
        find_task(&app, &key, parent_id).await?;
    }
    if let Some(Some(other)) = &input.waits_for {
        find_task(&app, &key, other).await?;
    }
    let input = TaskInput {
        id: None,
        at: None,
        content: input.content,
        description: input.description,
        priority: input.priority,
        project_id: input.project_id,
        section_id: input.section_id,
        parent_id: input.parent_id,
        due_date: input.due_date,
        due_time: input.due_time,
        recurrence: input.recurrence,
        assignee_id: input.assignee_id,
        turns: input.turns,
        labels: input.labels,
        wait_until: input.wait_until,
        waits_for: input.waits_for,
    };
    let user = key.user.clone();
    let Json(task) = tasks::update(State(app.clone()), user, Path(id), Json(input)).await?;
    Ok(Json(TaskOut::new(&app, task)))
}

async fn delete_task(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    key.require_write()?;
    find_task(&app, &key, &id).await?;
    tasks::delete(State(app), key.user, Path(id)).await
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Completion {
    today: Option<String>,
    due_date: Option<String>,
}

/// The task, with what completing it did.
#[derive(Serialize)]
struct CompletedOut {
    #[serde(flatten)]
    task: TaskOut,
    outcome: &'static str,
    /// The date that was completed, when the task has another one by now.
    completed_due_date: Option<String>,
}

async fn complete_task(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    input: Option<Json<Completion>>,
) -> Result<Json<CompletedOut>> {
    key.require_write()?;
    let before = find_task(&app, &key, &id).await?;
    let Json(input) = input.unwrap_or_default();
    let other_date = input.due_date.is_some() && input.due_date != before.due_date;
    let unchanged = before.completed_at.is_some() || before.recurrence.is_some() && other_date;
    let today = || key.user.settings.now().format("%Y-%m-%d").to_string();
    let input = Complete {
        today: input.today.unwrap_or_else(today),
        due_date: input.due_date,
        at: None,
        again: false,
    };
    let user = key.user.clone();
    if !unchanged {
        tasks::complete(State(app.clone()), user, Path(id.clone()), Json(input)).await?;
    }
    let task = find_task(&app, &key, &id).await?;
    let outcome = match task.completed_at {
        _ if unchanged => "unchanged",
        Some(_) => "completed",
        None => "repeated",
    };
    Ok(Json(CompletedOut {
        task: TaskOut::new(&app, task),
        outcome,
        completed_due_date: before.due_date.filter(|_| outcome == "repeated"),
    }))
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ReopenIn {
    due_date: Option<String>,
}

async fn reopen_task(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    input: Option<Json<ReopenIn>>,
) -> Result<Json<TaskOut>> {
    key.require_write()?;
    find_task(&app, &key, &id).await?;
    let Json(ReopenIn { due_date }) = input.unwrap_or_default();
    let (user, input) = (
        key.user.clone(),
        Reopen {
            due_date,
            own: false,
        },
    );
    tasks::reopen(
        State(app.clone()),
        user,
        Path(id.clone()),
        Query(input),
        None,
    )
    .await?;
    respond(&app, &key, &id).await
}

// Comments.

#[derive(Serialize)]
pub struct CommentOut {
    pub id: String,
    pub task_id: String,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    pub content: String,
    pub created_at: String,
}

async fn load_comments(app: &App, key: &Key, task_id: &str) -> Result<Vec<CommentOut>> {
    let id = Path(task_id.to_owned());
    let Json(comments) = tasks::comments(State(app.clone()), key.user.clone(), id).await?;
    let comments = comments.into_iter().map(|comment| CommentOut {
        id: comment.id,
        task_id: task_id.to_owned(),
        user_id: comment.user_id,
        user_name: comment.user_name,
        content: comment.content,
        created_at: timestamp(comment.created_at),
    });
    Ok(comments.collect())
}

async fn list_comments(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Items<CommentOut> {
    key.require_read()?;
    find_task(&app, &key, &id).await?;
    Ok(Json(load_comments(&app, &key, &id).await?.into()))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewComment {
    content: String,
}

async fn create_comment(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    Json(input): Json<NewComment>,
) -> Result<impl IntoResponse> {
    key.require_write()?;
    find_task(&app, &key, &id).await?;
    let input = tasks::CommentInput {
        id: None,
        at: None,
        content: input.content,
    };
    let (user, path) = (key.user.clone(), Path(id.clone()));
    let Json(created) = tasks::create_comment(State(app.clone()), user, path, Json(input)).await?;
    let comments = load_comments(&app, &key, &id).await?;
    let comment = comments.into_iter().find(|c| created["id"] == c.id);
    Ok((
        StatusCode::CREATED,
        Json(comment.ok_or_else(Error::not_found)?),
    ))
}

/// Check that a comment is on a task that the key has access to, and by its user.
async fn find_own_comment(app: &App, key: &Key, id: &str) -> Result<String> {
    key.require_write()?;
    let comment: Option<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT t.id, t.project_id, c.user_id FROM comments c JOIN tasks t ON t.id = c.task_id
         JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
         WHERE c.id = $2",
    )
    .bind(&key.user.id)
    .bind(id)
    .fetch_optional(&app.db)
    .await?;
    let (task_id, project_id, author) = comment.ok_or_else(Error::not_found)?;
    key.require_project(&project_id)?;
    if author.as_ref() != Some(&key.user.id) {
        return Err(Error::forbidden("This comment is by someone else"));
    }
    Ok(task_id)
}

async fn update_comment(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
    Json(input): Json<NewComment>,
) -> Result<Json<CommentOut>> {
    let task_id = find_own_comment(&app, &key, &id).await?;
    tasks::update_comment(&app, &key.user.id, &id, &input.content).await?;
    let comments = load_comments(&app, &key, &task_id).await?;
    let comment = comments.into_iter().find(|comment| comment.id == id);
    Ok(Json(comment.ok_or_else(Error::not_found)?))
}

async fn delete_comment(
    State(app): State<App>,
    key: Key,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    find_own_comment(&app, &key, &id).await?;
    tasks::delete_comment(State(app), key.user, Path(id)).await
}
