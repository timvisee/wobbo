//! Read-only calendar feed (iCalendar, RFC 5545) of tasks with a date. Calendar
//! apps can't sign in, so the address contains a secret.

use std::collections::{HashMap, HashSet};

use axum::{
    Json,
    extract::{Path, State},
    http::{StatusCode, header},
    response::IntoResponse,
};
use chrono::{DateTime, NaiveDate};
use serde_json::{Value, json};

use crate::{
    App,
    audit::{self, Area},
    auth::{User, hash_token, random_token},
    db::now,
    error::{Error, Result},
    recurrence::Rule,
    tasks::{self, Task},
};

/// Create an address for the feed, the previous one stops working.
pub async fn create(State(app): State<App>, user: User) -> Result<Json<Value>> {
    let token = random_token();
    set_token(&app, &user, Some(hash_token(&token))).await?;
    Ok(Json(
        json!({ "path": format!("/api/calendar/{token}.ics") }),
    ))
}

pub async fn delete(State(app): State<App>, user: User) -> Result<StatusCode> {
    set_token(&app, &user, None).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_token(app: &App, user: &User, hash: Option<String>) -> Result<()> {
    let action = match hash {
        Some(_) => "Created a link to their calendar",
        None => "Removed the link to their calendar",
    };
    let mut conn = app.db.acquire().await?;
    sqlx::query("UPDATE users SET calendar_token_hash = $1 WHERE id = $2")
        .bind(hash)
        .bind(&user.id)
        .execute(&mut *conn)
        .await?;
    audit::record(&mut conn, Area::Apps, &user.id, action).await?;
    drop(conn);
    app.hub.notify([user.id.clone()]);
    Ok(())
}

pub async fn feed(State(app): State<App>, Path(file): Path<String>) -> Result<impl IntoResponse> {
    let token = file.strip_suffix(".ics").unwrap_or(&file);
    let mut tx = app.db.begin().await?;
    let user_id: String = sqlx::query_scalar(
        "SELECT id FROM users WHERE calendar_token_hash = $1 AND disabled = 0
             AND (demo_until IS NULL OR demo_until > $2)",
    )
    .bind(hash_token(token))
    .bind(now())
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Error::not_found)?;
    let projects: HashMap<String, String> = sqlx::query_as(
        "SELECT p.id, COALESCE(m.own_name, p.name) FROM projects p
         JOIN project_members m ON m.project_id = p.id AND m.user_id = $1
         WHERE p.archived = 0 AND p.editing IS NULL",
    )
    .bind(&user_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let archived: HashSet<String> = sqlx::query_scalar(
        "SELECT s.id FROM sections s JOIN project_members m ON m.project_id = s.project_id
         WHERE m.user_id = $1 AND s.archived = 1",
    )
    .bind(&user_id)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let mut tasks = tasks::load_open(&mut tx, &user_id).await?;
    tasks.retain(|task| !(task.section_id.as_ref()).is_some_and(|id| archived.contains(id)));
    tx.commit().await?;

    let mut calendar = Calendar::default();
    calendar.line("BEGIN", "VCALENDAR");
    calendar.line("VERSION", "2.0");
    calendar.line("PRODID", "-//Wobbo//EN");
    calendar.line("X-WR-CALNAME", "Wobbo");
    calendar.line("REFRESH-INTERVAL;VALUE=DURATION", "PT1H");
    calendar.line("X-PUBLISHED-TTL", "PT1H");
    for task in &tasks {
        // Leave out what is up to someone else.
        let mine = task.assignee_id.as_ref().is_none_or(|id| *id == user_id);
        if let (true, None, Some(project)) =
            (mine, task.completed_at, projects.get(&task.project_id))
        {
            calendar.task(task, project, &app.config.public_url);
        }
    }
    calendar.line("END", "VCALENDAR");
    Ok((
        [(header::CONTENT_TYPE, "text/calendar; charset=utf-8")],
        calendar.0,
    ))
}

#[derive(Default)]
struct Calendar(String);

impl Calendar {
    fn task(&mut self, task: &Task, project: &str, public_url: &str) {
        let Some(date) = task
            .due_date
            .as_ref()
            .and_then(|d| d.parse::<NaiveDate>().ok())
        else {
            return;
        };
        let stamp = DateTime::from_timestamp_millis(now()).unwrap_or_default();
        self.line("BEGIN", "VEVENT");
        self.line("UID", &format!("{}@wobbo", task.id));
        self.line("DTSTAMP", &stamp.format("%Y%m%dT%H%M%SZ").to_string());
        // Without a timezone, as tasks are in the local time of the user too.
        let day = date.format("%Y%m%d");
        if let Some(time) = &task.due_time {
            self.line("DTSTART", &format!("{day}T{}00", time.replace(':', "")));
            self.line("DURATION", "PT30M");
        } else {
            self.line("DTSTART;VALUE=DATE", &day.to_string());
            self.line("TRANSP", "TRANSPARENT");
        }
        let rule = task.recurrence.as_deref().and_then(Rule::parse);
        if let Some(rule) = rule.and_then(|rule| rule.ical(date, task.due_time.is_some())) {
            self.line("RRULE", &rule);
        }
        self.line(
            "SUMMARY",
            &escape(&crate::notify::plain_name(&task.content)),
        );
        if !task.description.is_empty() {
            self.line("DESCRIPTION", &escape(&task.description));
        }
        self.line("CATEGORIES", &escape(project));
        self.line("URL", &format!("{public_url}/today?task={}", task.id));
        self.line("END", "VEVENT");
    }

    /// Write a line, folded to at most 75 bytes.
    fn line(&mut self, name: &str, value: &str) {
        let mut length = 0;
        for char in format!("{name}:{value}").chars() {
            if length + char.len_utf8() > 75 {
                self.0.push_str("\r\n ");
                length = 1;
            }
            self.0.push(char);
            length += char.len_utf8();
        }
        self.0.push_str("\r\n");
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\n")
        .replace('\n', "\\n")
        .replace(|char: char| char.is_control(), " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_and_escapes() {
        let mut calendar = Calendar::default();
        calendar.line("SUMMARY", &escape(&"é, ".repeat(60)));
        assert!(calendar.0.split("\r\n").all(|line| line.len() <= 75));
        let unfolded = calendar.0.replace("\r\n ", "");
        assert_eq!(unfolded, format!("SUMMARY:{}\r\n", "é\\, ".repeat(60)));
        assert_eq!(escape("a;b\\c\r\nd\te"), "a\\;b\\\\c\\nd e");
    }
}
