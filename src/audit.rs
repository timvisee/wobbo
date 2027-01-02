//! Remembers what matters for security: who signed in, who got access to what,
//! and what administrators did. It never says what is in tasks, nor the names
//! of projects, as administrators don't get to see those either.

use axum::{
    Json,
    extract::{Query, State},
    http::header,
    response::IntoResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::{
    App,
    auth::Admin,
    changes::client_ip,
    db::{Conn, new_id, now},
    error::Result,
};

#[derive(Clone, Copy)]
pub enum Area {
    SignIn,
    Accounts,
    Sharing,
    /// Access for other apps and devices.
    Apps,
    Data,
    Server,
}

impl Area {
    fn name(self) -> &'static str {
        match self {
            Self::SignIn => "sign-in",
            Self::Accounts => "accounts",
            Self::Sharing => "sharing",
            Self::Apps => "apps",
            Self::Data => "data",
            Self::Server => "server",
        }
    }
}

/// Also counted, to warn when it happens a lot.
pub const FAILED_SIGN_IN: &str = "Failed to sign in";

/// Remember what a user did.
pub async fn record(conn: &mut Conn, area: Area, user_id: &str, action: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (id, at, area, user_id, user_name, user_email, ip, action, by_demo)
         SELECT $1, $2, $3, u.id, u.name, u.email, $4, $5,
             CASE WHEN u.demo_until IS NULL THEN 0 ELSE 1 END FROM users u WHERE u.id = $6",
    )
    .bind(new_id())
    .bind(now())
    .bind(area.name())
    .bind(client_ip())
    .bind(action)
    .bind(user_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// The same for something without an account, such as the command line.
pub async fn record_other(
    conn: &mut Conn,
    area: Area,
    name: &str,
    email: &str,
    action: &str,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO audit_log (id, at, area, user_id, user_name, user_email, ip, action)
         VALUES ($1, $2, $3, NULL, $4, $5, $6, $7)",
    )
    .bind(new_id())
    .bind(now())
    .bind(area.name())
    .bind(name)
    .bind(email)
    .bind(client_ip())
    .bind(action)
    .execute(conn)
    .await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
struct Entry {
    id: String,
    at: i64,
    area: String,
    user_id: Option<String>,
    user_name: String,
    user_email: String,
    ip: String,
    action: String,
}

#[derive(Deserialize)]
pub struct Filter {
    #[serde(default)]
    area: String,
    #[serde(default)]
    user: String,
    /// Words to look for.
    #[serde(default)]
    q: String,
    /// Continue after this entry.
    #[serde(default)]
    before: String,
}

/// A pattern for LIKE that finds this text anywhere, with `\` as escape.
pub fn containing(text: &str) -> String {
    let mut pattern = String::from("%");
    for letter in text.trim().to_lowercase().chars() {
        if matches!(letter, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(letter);
    }
    pattern + "%"
}

impl Filter {
    /// The latest entries first.
    async fn find(&self, conn: &mut Conn, before: &str, limit: i64) -> Result<Vec<Entry>> {
        // Only what is asked for, so that the indexes are of use.
        let mut sql = String::from("SELECT * FROM audit_log WHERE 1 = 1");
        let mut values = vec![];
        for (condition, value) in [
            ("id < ", before.to_owned()),
            ("area = ", self.area.clone()),
            ("user_id = ", self.user.clone()),
        ] {
            if !value.is_empty() {
                values.push(value);
                sql += &format!(" AND {condition}${}", values.len());
            }
        }
        if !self.q.trim().is_empty() {
            values.push(containing(&self.q));
            sql += &format!(
                " AND lower(user_name || ' ' || user_email || ' ' || ip || ' ' || action)
                  LIKE ${} ESCAPE '\\'",
                values.len()
            );
        }
        sql += &format!(" ORDER BY id DESC LIMIT {limit}");
        let mut query = sqlx::query_as(sqlx::AssertSqlSafe(sql));
        for value in values {
            query = query.bind(value);
        }
        Ok(query.fetch_all(conn).await?)
    }
}

const PAGE: i64 = 100;

pub async fn list(
    State(app): State<App>,
    _admin: Admin,
    Query(filter): Query<Filter>,
) -> Result<Json<Value>> {
    let mut conn = app.db.acquire().await?;
    let mut entries = filter.find(&mut conn, &filter.before, PAGE + 1).await?;
    let more = entries.len() > PAGE as usize;
    entries.truncate(PAGE as usize);
    let next = entries.last().filter(|_| more).map(|entry| &entry.id);
    Ok(Json(json!({ "next": next, "entries": entries })))
}

/// More than this is better read from the database itself.
const MAX_EXPORTED: usize = 100_000;

pub async fn export(
    State(app): State<App>,
    admin: Admin,
    Query(filter): Query<Filter>,
) -> Result<impl IntoResponse> {
    let mut csv = String::from("time,area,name,email,address,action\r\n");
    let (mut before, mut count) = (String::new(), 0);
    loop {
        // Others get their turn in between.
        let mut conn = app.db.acquire().await?;
        let entries = filter.find(&mut conn, &before, 5000).await?;
        let Some(last) = entries.last().filter(|_| count < MAX_EXPORTED) else {
            record(&mut conn, Area::Data, &admin.0.id, "Downloaded the log").await?;
            break;
        };
        before = last.id.clone();
        count += entries.len();
        for entry in &entries {
            let at = chrono::DateTime::from_timestamp_millis(entry.at).unwrap_or_default();
            let at = at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            let cells = [
                &at,
                &entry.area,
                &entry.user_name,
                &entry.user_email,
                &entry.ip,
                &entry.action,
            ];
            csv += &cells.map(|text| cell(text)).join(",");
            csv += "\r\n";
        }
    }
    let headers = [
        (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
        (
            header::CONTENT_DISPOSITION,
            "attachment; filename=\"wobbo-log.csv\"",
        ),
    ];
    Ok((headers, csv))
}

/// Spreadsheets run what starts like a formula, and people choose their names.
fn cell(text: &str) -> String {
    let formula = text.starts_with(['=', '+', '-', '@', '\t', '\r']);
    let quote = if formula { "'" } else { "" };
    format!("\"{quote}{}\"", text.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_are_only_text() {
        assert_eq!(cell("Say \"hi\", Ben"), "\"Say \"\"hi\"\", Ben\"");
        assert_eq!(cell("=1+1"), "\"'=1+1\"");
    }

    #[test]
    fn patterns_have_no_wildcards_of_their_own() {
        assert_eq!(containing(" 50%_A\\ "), "%50\\%\\_a\\\\%");
    }
}
