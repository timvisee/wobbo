//! Tells administrators when something on the server fails, such as a backup.
//! They get a notification, and an email when it starts and when it's over.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::Next,
    response::Response,
};
use serde_json::{Value, json};

use crate::{
    App, audit,
    config::Webhooks,
    db::{Conn, DAY_MS, now},
    error::Result,
    notify,
};

const HOUR_MS: i64 = 60 * 60_000;
/// How often to send another email while a problem lasts.
const REMIND_MS: i64 = 3 * DAY_MS;
/// Something that comes and goes doesn't get an email each time.
const QUIET_MS: i64 = 12 * HOUR_MS;
/// One mistake can happen, and doesn't have to be a problem of the server.
const MANY_ERRORS: usize = 5;
/// The same goes for an address that doesn't exist.
const MANY_EMAILS: u64 = 3;
/// Wrong passwords within an hour. People make mistakes, but not this many.
const MANY_GUESSES: i64 = 100;
const LITTLE_ROOM: u64 = 500_000_000;

#[derive(Clone, Default)]
pub struct Problems {
    /// When the server failed to answer, the latest last.
    errors: Arc<Mutex<VecDeque<i64>>>,
    /// Only one check at a time, or an email would be sent twice.
    checking: Arc<tokio::sync::Mutex<()>>,
}

impl Problems {
    fn add_error(&self) {
        let mut errors = self.errors.lock().unwrap();
        errors.push_back(now());
        if errors.len() > MANY_ERRORS {
            errors.pop_front();
        }
    }

    fn has_errors(&self) -> bool {
        let errors = self.errors.lock().unwrap();
        errors.len() == MANY_ERRORS && errors[0] > now() - HOUR_MS
    }
}

/// Count the answers that say that something went wrong in here.
pub async fn watch(State(app): State<App>, request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    if response.status() == StatusCode::INTERNAL_SERVER_ERROR {
        app.problems.add_error();
    }
    response
}

struct Found {
    name: &'static str,
    title: String,
    detail: String,
}

#[derive(sqlx::FromRow)]
struct Row {
    name: String,
    title: String,
    detail: String,
    since: i64,
    fixed_at: Option<i64>,
    mailed_at: Option<i64>,
    told_at: Option<i64>,
}

impl Row {
    fn needs_email(&self, now: i64) -> bool {
        self.is_due(self.mailed_at, now)
    }

    /// Whether to tell about it, if that was done then.
    fn is_due(&self, last: Option<i64>, now: i64) -> bool {
        match last {
            _ if self.fixed_at.is_some() => false,
            None => true,
            // Only who made it can do something about it.
            Some(at) if self.name == "webhooks" && at >= self.since => false,
            Some(at) if at < self.since => now - at > QUIET_MS,
            Some(at) => now - at > REMIND_MS,
        }
    }
}

async fn load(conn: &mut Conn) -> Result<Vec<Row>> {
    Ok(
        sqlx::query_as("SELECT * FROM problems ORDER BY since, name")
            .fetch_all(conn)
            .await?,
    )
}

/// What is wrong now, for administrators.
pub async fn describe(conn: &mut Conn) -> Result<Value> {
    let rows = load(conn).await?;
    let open = rows.iter().filter(|row| row.fixed_at.is_none());
    Ok(open
        .map(|row| json!({ "name": row.name, "title": row.title, "detail": row.detail, "since": row.since }))
        .collect())
}

impl App {
    async fn find_problems(&self) -> Result<Vec<Found>> {
        let mut found = vec![];
        let failed: Vec<(String, String)> =
            sqlx::query_as("SELECT name, message FROM jobs WHERE failed = 1 ORDER BY name")
                .fetch_all(&self.db)
                .await?;
        for (name, message) in failed {
            // Whoever starts one of the others sees what happens.
            let (name, title) = match name.as_str() {
                // Nothing tries again, and nobody expects one.
                "backup" if self.options().backup_days == 0 || self.backup_dir().is_none() => {
                    continue;
                }
                "backup" => ("backup", "The last backup failed"),
                "clean-up" => ("clean-up", "Cleaning up old data failed"),
                _ => continue,
            };
            found.push(Found {
                name,
                title: title.into(),
                detail: format!("{message}. It tries again every hour."),
            });
        }
        let (free, _) = self.disk_space().unwrap_or((u64::MAX, 0));
        // The next backup has to fit as well.
        let needed = LITTLE_ROOM.max(self.database_bytes().await? as u64 * 2);
        if free < needed {
            found.push(Found {
                name: "disk",
                title: "The disk is almost full".into(),
                detail: format!(
                    "There is {} MB left. When it's full, nobody can save anything.",
                    free / 1_000_000
                ),
            });
        }
        if let Some(reason) = self.mail.keeps_failing(MANY_EMAILS) {
            found.push(Found {
                name: "email",
                title: "Emails can't be sent".into(),
                detail: reason,
            });
        }
        if self.problems.has_errors() {
            found.push(Found {
                name: "errors",
                title: "Something keeps going wrong".into(),
                detail: "The server failed to do what people asked for, several times within an \
                         hour. Its log says why."
                    .into(),
            });
        }
        let guesses: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM audit_log WHERE at > $1 AND action = $2")
                .bind(now() - HOUR_MS)
                .bind(audit::FAILED_SIGN_IN)
                .fetch_one(&self.db)
                .await?;
        if guesses >= MANY_GUESSES {
            found.push(Found {
                name: "guesses",
                title: "Someone may be guessing passwords".into(),
                detail: "There were more than 100 failed attempts to sign in within an hour. The audit \
                         log says for which accounts, and from where. After too many, Wobbo refuses \
                         more for a while."
                    .into(),
            });
        }
        let stopped: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM webhooks w JOIN users u ON u.id = w.user_id AND u.disabled = 0
                 WHERE w.problem IS NOT NULL",
        )
        .fetch_one(&self.db)
        .await?;
        if stopped > 0 && self.options().webhooks != Webhooks::Off {
            found.push(Found {
                name: "webhooks",
                title: match stopped {
                    1 => "A webhook stopped".into(),
                    count => format!("{count} webhooks stopped"),
                },
                detail: "It failed too often, or was told to stop. Whoever made it can see why in the settings, and \
                         turn it on again."
                    .into(),
            });
        }
        Ok(found)
    }

    /// Compare what is wrong with what was, and tell administrators.
    pub async fn check_problems(&self) -> Result<()> {
        // Things are supposed to break then.
        if self.options().maintenance {
            return Ok(());
        }
        let _guard = self.problems.checking.lock().await;
        let found = self.find_problems().await?;
        let mut tx = self.write().await?;
        let before = load(&mut tx).await?;
        let now = now();
        for Found {
            name,
            title,
            detail,
        } in &found
        {
            if !before
                .iter()
                .any(|row| row.name == *name && row.fixed_at.is_none())
            {
                tracing::warn!("{title}: {detail}");
            }
            sqlx::query(
                "INSERT INTO problems (name, title, detail, since) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (name) DO UPDATE SET title = excluded.title, detail = excluded.detail,
                    since = CASE WHEN problems.fixed_at IS NULL THEN problems.since
                        ELSE excluded.since END,
                    fixed_at = NULL",
            )
            .bind(*name)
            .bind(title)
            .bind(detail)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        let over: Vec<_> = before
            .iter()
            .filter(|row| row.fixed_at.is_none())
            .filter(|row| found.iter().all(|found| found.name != row.name))
            .collect();
        for row in &over {
            sqlx::query("DELETE FROM notices WHERE problem = $1")
                .bind(&row.name)
                .execute(&mut *tx)
                .await?;
            sqlx::query("UPDATE problems SET fixed_at = $1 WHERE name = $2")
                .bind(now)
                .bind(&row.name)
                .execute(&mut *tx)
                .await?;
        }
        let after = load(&mut tx).await?;
        let admins: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, email FROM users WHERE is_admin = 1 AND disabled = 0 ORDER BY id",
        )
        .fetch_all(&mut *tx)
        .await?;
        // On their devices and in the app, also without a mail server.
        let mut told = false;
        let due = after.iter().filter(|row| row.is_due(row.told_at, now));
        // Nobody signed up yet on a new server.
        for row in due.filter(|_| !admins.is_empty()) {
            for (id, _) in &admins {
                let problem = notify::Problem {
                    kind: "problem",
                    name: &row.name,
                    title: &row.title,
                    text: &row.detail,
                };
                notify::tell_problem(self, &mut tx, id, problem).await?;
            }
            sqlx::query("UPDATE problems SET told_at = $1 WHERE name = $2")
                .bind(now)
                .bind(&row.name)
                .execute(&mut *tx)
                .await?;
            told = true;
        }
        tx.commit().await?;
        if told {
            self.notifications.wake();
        }

        let shown = |rows: &[Row]| -> Vec<_> {
            let open = rows.iter().filter(|row| row.fixed_at.is_none());
            open.map(|row| (row.name.clone(), row.title.clone(), row.detail.clone()))
                .collect()
        };
        if told || shown(&before) != shown(&after) {
            self.hub.notify(admins.iter().map(|(id, _)| id.clone()));
        }

        let options = self.options();
        if !options.problem_emails || !self.mail.enabled() {
            return Ok(());
        }
        let new: Vec<_> = after.iter().filter(|row| row.needs_email(now)).collect();
        // Not when nobody heard that it was there.
        let over: Vec<_> = over
            .into_iter()
            .filter(|row| row.mailed_at.is_some_and(|at| at >= row.since))
            .collect();
        if new.is_empty() && over.is_empty() {
            return Ok(());
        }
        let to: Vec<_> = match options.problem_address.as_str() {
            "" => admins.into_iter().map(|(_, email)| email).collect(),
            address => vec![address.to_owned()],
        };
        let (subject, text) = compose(&options.name, &new, &over);
        let link = format!("{}/admin", self.config.public_url);
        let mut arrived = false;
        for to in to {
            let accent = crate::mail::Accent::named(&options.accent);
            let button = Some(("Open administration", &*link));
            let sent = self.mail.send(&to, &subject, &text, button, accent);
            match sent.await {
                Ok(()) => arrived = true,
                Err(error) => tracing::warn!("failed to tell an administrator: {error:#}"),
            }
        }
        // Otherwise it's tried again at the next check.
        if arrived {
            for row in new {
                sqlx::query("UPDATE problems SET mailed_at = $1 WHERE name = $2")
                    .bind(now)
                    .bind(&row.name)
                    .execute(&self.db)
                    .await?;
            }
        }
        Ok(())
    }
}

/// The subject and text of an email.
fn compose(server: &str, new: &[&Row], over: &[&Row]) -> (String, String) {
    let subject = match (new, over) {
        ([one], _) => one.title.clone(),
        ([], [one]) => format!("Solved: {}", one.title),
        ([], _) => "Problems were solved".into(),
        _ => format!("{} problems", new.len()),
    };
    let mut parts: Vec<_> = match new {
        // The title is right above it.
        [one] => vec![one.detail.clone()],
        _ => (new.iter())
            .map(|row| format!("{}\n{}", row.title, row.detail))
            .collect(),
    };
    let over = if parts.is_empty() && over.len() == 1 {
        &[]
    } else {
        over
    };
    parts.extend(over.iter().map(|row| format!("Solved: {}", row.title)));
    parts.push(format!(
        "You get this as an administrator of {server}. You can turn these emails off in its settings."
    ));
    (format!("{server}: {subject}"), parts.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn does_not_send_too_many() {
        let now = 1000 * DAY_MS;
        let row = |since, fixed_at, mailed_at| Row {
            name: "backup".into(),
            title: String::new(),
            detail: String::new(),
            since,
            fixed_at,
            mailed_at,
            told_at: None,
        };
        assert!(row(now, None, None).needs_email(now));
        assert!(!row(now, Some(now), None).needs_email(now));
        // While it lasts.
        assert!(!row(now - DAY_MS, None, Some(now - DAY_MS)).needs_email(now));
        assert!(row(now - 4 * DAY_MS, None, Some(now - 4 * DAY_MS)).needs_email(now));
        // When it comes back.
        assert!(!row(now, None, Some(now - HOUR_MS)).needs_email(now));
        assert!(row(now, None, Some(now - DAY_MS)).needs_email(now));
    }
}
