//! Wall displays: a page for a screen in the kitchen, that shows who does what.
//! It is read-only and opens with a secret link. Follows the same rules as guest
//! links, apart from showing names, as that is the point.

use std::{
    collections::{BTreeSet, HashMap},
    convert::Infallible,
};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    middleware,
    response::sse::{Event, Sse},
    routing::get,
};
use chrono::Days;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_stream::Stream;

use crate::{
    App, assets,
    audit::{self, Area},
    auth::{ClientIp, User, clean_text, network, random_token},
    db::{Conn, DAY_MS, Flag, new_id, now},
    error::{Error, Result},
    guests::{hide_response, watch},
    labels, projects, tasks, waiting,
};

const MAX_DISPLAYS: i64 = 20;
const MAX_LABELS: usize = 50;
/// Days ahead that are sent. A bit more than what is shown, for a display that
/// lost its connection.
const DAYS_AHEAD: u64 = 8;
const MINUTE_MS: i64 = 60_000;

#[derive(sqlx::FromRow)]
struct Display {
    id: String,
    user_id: String,
    token: String,
    name: String,
    theme: String,
    clock: String,
    #[sqlx(try_from = "i64")]
    all_projects: Flag,
    group_by: String,
    /// As JSON.
    labels: String,
    /// Where the screen hangs, which stays the same when its owner travels.
    timezone: Option<String>,
    created_at: i64,
    last_used_at: Option<i64>,
}

impl Display {
    /// Only show tasks with one of these, or everything when empty.
    fn labels(&self) -> Result<BTreeSet<String>> {
        Ok(serde_json::from_str(&self.labels)?)
    }

    fn timezone<'a>(&'a self, owner: &'a User) -> &'a str {
        let chosen = self.timezone.as_deref();
        chosen
            .or_else(|| owner.settings.text("timezone"))
            .unwrap_or("UTC")
    }

    async fn projects(&self, conn: &mut Conn) -> Result<Option<BTreeSet<String>>> {
        if self.all_projects.0 {
            return Ok(None);
        }
        let ids: Vec<String> = sqlx::query_scalar(
            "SELECT project_id FROM wall_display_projects WHERE display_id = $1",
        )
        .bind(&self.id)
        .fetch_all(conn)
        .await?;
        Ok(Some(ids.into_iter().collect()))
    }

    async fn describe(&self, conn: &mut Conn) -> Result<Value> {
        Ok(json!({
            "id": self.id, "token": self.token, "name": self.name, "theme": self.theme, "clock": self.clock,
            "project_ids": self.projects(conn).await?, "last_used_at": self.last_used_at,
            "group_by": self.group_by, "labels": self.labels()?, "timezone": self.timezone,
        }))
    }
}

// Managing displays, for who they belong to.

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayInput {
    name: String,
    theme: String,
    clock: String,
    /// All of them if missing.
    project_ids: Option<BTreeSet<String>>,
    #[serde(default = "by_person")]
    group_by: String,
    /// Only tasks with one of these. Shows everything when empty.
    #[serde(default)]
    labels: Vec<String>,
    /// That of the owner for a new one, and stays as it is otherwise.
    timezone: Option<String>,
}

fn by_person() -> String {
    "person".to_owned()
}

async fn save(conn: &mut Conn, display: &mut Display, input: DisplayInput) -> Result<()> {
    display.name = clean_text(&input.name, "Name", 100)?;
    if !["auto", "light", "dark"].contains(&input.theme.as_str()) {
        return Err(Error::bad("Unknown theme"));
    }
    if !["auto", "12", "24"].contains(&input.clock.as_str()) {
        return Err(Error::bad("Unknown time format"));
    }
    if !["person", "project", "label", "priority", "none"].contains(&input.group_by.as_str()) {
        return Err(Error::bad("Unknown grouping"));
    }
    if input.labels.len() > MAX_LABELS {
        return Err(Error::bad("Choose fewer labels"));
    }
    if let Some(timezone) = input.timezone {
        if timezone.parse::<chrono_tz::Tz>().is_err() {
            return Err(Error::bad("Unknown time zone"));
        }
        display.timezone = Some(timezone);
    }
    let labels: BTreeSet<String> = (input.labels.iter())
        .map(|label| tasks::clean_label(label))
        .collect::<Result<_>>()?;
    let labels = json!(labels).to_string();
    if input.project_ids.as_ref().is_some_and(|ids| ids.is_empty()) {
        return Err(Error::bad("Choose at least one project"));
    }
    sqlx::query(
        "INSERT INTO wall_displays (id, user_id, token, name, theme, clock, all_projects, created_at, group_by, labels, timezone)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name, theme = excluded.theme,
            clock = excluded.clock, all_projects = excluded.all_projects,
            group_by = excluded.group_by, labels = excluded.labels,
            timezone = excluded.timezone",
    )
    .bind(&display.id)
    .bind(&display.user_id)
    .bind(&display.token)
    .bind(&display.name)
    .bind(&input.theme)
    .bind(&input.clock)
    .bind(input.project_ids.is_none() as i64)
    .bind(display.created_at)
    .bind(&input.group_by)
    .bind(&labels)
    .bind(&display.timezone)
    .execute(&mut *conn)
    .await?;
    display.theme = input.theme;
    display.clock = input.clock;
    display.group_by = input.group_by;
    display.labels = labels;
    display.all_projects = Flag(input.project_ids.is_none());
    sqlx::query("DELETE FROM wall_display_projects WHERE display_id = $1")
        .bind(&display.id)
        .execute(&mut *conn)
        .await?;
    for id in input.project_ids.into_iter().flatten() {
        projects::require_member(conn, &display.user_id, &id).await?;
        sqlx::query("INSERT INTO wall_display_projects (display_id, project_id) VALUES ($1, $2)")
            .bind(&display.id)
            .bind(&id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Keep showing the same tasks after renaming a label. Deleted labels stay, as
/// the display would show everything without any.
/// Goes before the tasks get the new one, which tells whose displays show them.
pub async fn rename_label(conn: &mut Conn, user_id: &str, from: &str, to: &str) -> Result<()> {
    // Those of others only when they show one of these tasks. And not when that
    // would also show tasks with the new label that this person can't see.
    let displays: Vec<Display> = sqlx::query_as(
        "SELECT * FROM wall_displays d WHERE d.user_id = $1 OR (EXISTS (
             SELECT 1 FROM task_labels l JOIN tasks t ON t.id = l.task_id
             JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
             JOIN project_members o ON o.project_id = t.project_id AND o.user_id = d.user_id
             WHERE l.name = $2 AND (d.all_projects = 1 OR EXISTS (SELECT 1 FROM wall_display_projects p
                 WHERE p.display_id = d.id AND p.project_id = t.project_id))
         ) AND NOT EXISTS (
             SELECT 1 FROM task_labels l JOIN tasks t ON t.id = l.task_id
             JOIN project_members o ON o.project_id = t.project_id AND o.user_id = d.user_id
             WHERE l.name = $3 AND NOT EXISTS (SELECT 1 FROM project_members m
                 WHERE m.project_id = t.project_id AND m.user_id = $1)
         ))",
    )
    .bind(user_id)
    .bind(from)
    .bind(to)
    .fetch_all(&mut *conn)
    .await?;
    for display in displays {
        let mut labels = display.labels()?;
        if labels.contains(from) {
            // Others can still have the old one, in projects of their own.
            if display.user_id == user_id {
                labels.remove(from);
            } else if labels.len() >= MAX_LABELS {
                continue;
            }
            labels.insert(to.to_owned());
            sqlx::query("UPDATE wall_displays SET labels = $1 WHERE id = $2")
                .bind(json!(labels).to_string())
                .bind(&display.id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

pub async fn list(State(app): State<App>, user: User) -> Result<Json<Vec<Value>>> {
    let mut tx = app.db.begin().await?;
    let displays: Vec<Display> =
        sqlx::query_as("SELECT * FROM wall_displays WHERE user_id = $1 ORDER BY created_at, id")
            .bind(&user.id)
            .fetch_all(&mut *tx)
            .await?;
    let mut list = vec![];
    for display in displays {
        list.push(display.describe(&mut tx).await?);
    }
    Ok(Json(list))
}

pub async fn create(
    State(app): State<App>,
    user: User,
    Json(input): Json<DisplayInput>,
) -> Result<Json<Value>> {
    let mut tx = app.write().await?;
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM wall_displays WHERE user_id = $1")
        .bind(&user.id)
        .fetch_one(&mut *tx)
        .await?;
    if count >= MAX_DISPLAYS {
        return Err(Error::bad(format!(
            "You can have at most {MAX_DISPLAYS} displays, delete one first"
        )));
    }
    let mut display = Display {
        id: new_id(),
        user_id: user.id,
        token: random_token(),
        name: String::new(),
        theme: String::new(),
        clock: String::new(),
        all_projects: Flag(true),
        group_by: String::new(),
        labels: String::new(),
        timezone: user.settings.text("timezone").map(str::to_owned),
        created_at: now(),
        last_used_at: None,
    };
    save(&mut tx, &mut display, input).await?;
    let result = display.describe(&mut tx).await?;
    audit::record(
        &mut tx,
        Area::Apps,
        &display.user_id,
        "Created a wall display",
    )
    .await?;
    tx.commit().await?;
    Ok(Json(result))
}

pub async fn update(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
    Json(input): Json<DisplayInput>,
) -> Result<Json<Value>> {
    let mut tx = app.write().await?;
    let mut display: Display =
        sqlx::query_as("SELECT * FROM wall_displays WHERE id = $1 AND user_id = $2")
            .bind(&id)
            .bind(&user.id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(Error::not_found)?;
    save(&mut tx, &mut display, input).await?;
    let result = display.describe(&mut tx).await?;
    audit::record(&mut tx, Area::Apps, &user.id, "Changed a wall display").await?;
    tx.commit().await?;
    // Also reaches the display.
    app.hub.notify([user.id]);
    Ok(Json(result))
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<String>,
) -> Result<StatusCode> {
    let mut conn = app.db.acquire().await?;
    let done = sqlx::query("DELETE FROM wall_displays WHERE id = $1 AND user_id = $2")
        .bind(&id)
        .bind(&user.id)
        .execute(&mut *conn)
        .await?;
    if done.rows_affected() > 0 {
        audit::record(&mut conn, Area::Apps, &user.id, "Deleted a wall display").await?;
    }
    drop(conn);
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

// What a display shows.

pub fn router() -> Router<App> {
    Router::new()
        .route("/", get(show))
        .route("/events", get(stream))
        .layer(middleware::map_response(hide_response))
}

fn gone() -> Error {
    Error::Client(StatusCode::NOT_FOUND, "This display doesn't exist".into())
}

async fn find(conn: &mut Conn, token: &str) -> Result<(Display, User)> {
    let display: Display = sqlx::query_as("SELECT * FROM wall_displays WHERE token = $1")
        .bind(token)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(gone)?;
    let owner = User::find(conn, &display.user_id).await?.ok_or_else(gone)?;
    Ok((display, owner))
}

pub async fn name(app: &App, token: &str) -> Result<String> {
    let mut conn = app.db.acquire().await?;
    let (display, _) = find(&mut conn, token).await?;
    Ok(display.name)
}

/// First names, unless that isn't clear.
fn short_names(names: Vec<(String, String)>) -> Vec<(String, String)> {
    let first = |name: &str| name.split_whitespace().next().unwrap_or(name).to_owned();
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (_, name) in &names {
        *counts.entry(first(name).to_lowercase()).or_default() += 1;
    }
    let short = names.into_iter().map(|(id, name)| {
        let clear = counts[&first(&name).to_lowercase()] == 1;
        (id, if clear { first(&name) } else { name })
    });
    short.collect()
}

async fn view(conn: &mut Conn, display: &Display, owner: &User) -> Result<Value> {
    let chosen = display.projects(conn).await?;
    let mut projects = projects::load_all(conn, &owner.id).await?;
    projects.retain(|project| {
        !project.archived.0
            && project.editing.is_none()
            && chosen.as_ref().is_none_or(|ids| ids.contains(&project.id))
    });
    let mut members: HashMap<&str, Vec<String>> = HashMap::new();
    let mut people = vec![];
    for project in &projects {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT u.id, u.name FROM project_members m JOIN users u ON u.id = m.user_id
             WHERE m.project_id = $1 AND u.disabled = 0 ORDER BY u.name, u.id",
        )
        .bind(&project.id)
        .fetch_all(&mut *conn)
        .await?;
        let ids = rows.iter().map(|(id, _)| id.clone()).collect();
        members.insert(&project.id, ids);
        for person in rows {
            if !people.contains(&person) {
                people.push(person);
            }
        }
    }
    // The owner goes first, others by name.
    people.sort_by_key(|(id, name)| (*id != owner.id, name.to_lowercase()));
    let people = short_names(people);
    let index = |id: &str| people.iter().position(|(other, _)| other == id);

    let zone: chrono_tz::Tz = (display.timezone(owner).parse()).unwrap_or(chrono_tz::UTC);
    let today = chrono::Utc::now().with_timezone(&zone).date_naive();
    let until = today + Days::new(DAYS_AHEAD);
    let until = until.format("%Y-%m-%d").to_string();
    let tasks = tasks::load_due(conn, &owner.id, &until, now() - DAY_MS).await?;
    let hidden = waiting::hidden(conn, &owner.id, &today.to_string()).await?;
    let only = display.labels()?;
    let shows = |label: &&String| only.is_empty() || only.contains(*label);
    let tasks: Vec<Value> = tasks
        .iter()
        .filter(|task| !hidden.contains(&task.id))
        .filter(|task| only.is_empty() || !only.is_disjoint(&task.labels))
        .filter_map(|task| {
            let place = projects.iter().position(|p| p.id == task.project_id)?;
            let project = &projects[place];
            // In a project of one, everything is up to that person.
            let person = match (&task.assignee_id, members[project.id.as_str()].as_slice()) {
                (Some(id), _) => index(id),
                (None, [only]) => index(only),
                _ => None,
            };
            Some(json!({
                "id": task.id, "content": crate::notify::plain_name(&task.content), "person": person, "priority": task.priority,
                "due_date": task.due_date, "due_time": task.due_time, "recurrence": task.recurrence,
                "completed_at": task.completed_at, "last_done_at": task.last_done_at, "project": place,
                "labels": task.labels.iter().filter(shows).collect::<Vec<_>>(),
            }))
        })
        .collect();
    // Nothing about those without a task here.
    let used: BTreeSet<Option<u64>> = tasks.iter().map(|task| task["project"].as_u64()).collect();
    let projects: Vec<_> = (projects.iter().enumerate())
        .map(|(i, project)| {
            let name = used.contains(&Some(i as u64)).then_some(&project.name);
            json!({ "name": name, "color": project.color })
        })
        .collect();
    let colors = labels::load(conn, &owner.id).await?;
    let colors: serde_json::Map<String, Value> = (colors.into_iter())
        .filter(|label| shows(&&label.name))
        .map(|label| (label.name, json!(label.color)))
        .collect();
    let names: Vec<_> = people.iter().map(|(_, name)| name).collect();
    Ok(json!({
        "name": display.name, "theme": display.theme, "clock": display.clock,
        "accent": owner.settings.text("accent"),
        "timezone": display.timezone(owner),
        "group_by": display.group_by, "only": only,
        "people": names, "projects": projects, "label_colors": colors, "tasks": tasks,
        // Tells the page to load itself again after an update.
        "version": assets::version("wall.html"),
        "demo_until": owner.demo_until,
    }))
}

fn check(app: &App, display: &Display, ip: &str) -> Result<()> {
    let key = format!("wall {} {}", display.id, network(ip));
    app.guests.check(key, 120, MINUTE_MS)
}

async fn show(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
) -> Result<Json<Value>> {
    let mut tx = app.db.begin().await?;
    let (display, owner) = find(&mut tx, &token).await?;
    check(&app, &display, &ip)?;
    let view = view(&mut tx, &display, &owner).await?;
    tx.commit().await?;
    if display
        .last_used_at
        .is_none_or(|at| at < now() - 10 * MINUTE_MS)
    {
        sqlx::query(
            "UPDATE wall_displays SET last_used_at = $1, timezone = COALESCE(timezone, $2)
             WHERE id = $3",
        )
        .bind(now())
        .bind(owner.settings.text("timezone"))
        .bind(&display.id)
        .execute(&app.db)
        .await?;
    }
    Ok(Json(view))
}

async fn stream(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let mut conn = app.db.acquire().await?;
    let (display, owner) = find(&mut conn, &token).await?;
    drop(conn);
    check(&app, &display, &ip)?;
    let guard = app.guests.stream(&display.id)?;
    let load = {
        let app = app.clone();
        move || {
            let (app, token) = (app.clone(), token.clone());
            async move {
                let mut tx = app.db.begin().await?;
                let (display, owner) = find(&mut tx, &token).await?;
                let view = view(&mut tx, &display, &owner).await?;
                tx.commit().await?;
                Ok(view)
            }
        }
    };
    Ok(watch(&app, owner.id, guard, load))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let names = ["Anna Smith", "Bob", "anna Jones", "Eve de Wit"];
        let names = names.map(|name| (name.to_owned(), name.to_owned()));
        let short = short_names(names.into()).into_iter();
        let short: Vec<_> = short.map(|(_, name)| name).collect();
        assert_eq!(short, ["Anna Smith", "Bob", "anna Jones", "Eve"]);
    }
}
