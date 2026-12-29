//! Database access. All SQL is written in the subset shared by PostgreSQL and
//! SQLite, so one set of queries and migrations serves both.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use sqlx::any::AnyPoolOptions;

pub type Db = sqlx::AnyPool;
pub type Conn = sqlx::AnyConnection;

pub async fn connect(url: &str) -> Result<Db> {
    sqlx::any::install_default_drivers();
    let options = if url.starts_with("sqlite:") {
        // A single connection serializes writers, which avoids SQLITE_BUSY, and
        // keeps in-memory databases alive.
        AnyPoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
    } else if url.starts_with("postgres:") || url.starts_with("postgresql:") {
        AnyPoolOptions::new().max_connections(20)
    } else {
        bail!("database URL must start with postgres:// or sqlite://");
    };
    let db = options
        .connect(url)
        .await
        .context("failed to connect to the database")?;
    sqlx::migrate!()
        .run(&db)
        .await
        .context("failed to migrate the database")?;
    crate::changes::install(&db, url.starts_with("postgres")).await?;
    Ok(db)
}

/// Boolean column. Stored as an integer because sqlx's `Any` driver has no
/// boolean support for SQLite.
#[derive(Clone, Copy, Debug, Serialize, PartialEq)]
#[serde(transparent)]
pub struct Flag(pub bool);

impl From<i64> for Flag {
    fn from(value: i64) -> Self {
        Self(value != 0)
    }
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Use the ID a client chose for something new, or make one up. Clients choose
/// IDs so that they can refer to things made offline, and so that sending the
/// same request twice doesn't create a duplicate.
pub fn client_id(id: Option<String>) -> Result<String, crate::error::Error> {
    let Some(id) = id else { return Ok(new_id()) };
    let valid = uuid::Uuid::parse_str(&id).is_ok_and(|parsed| parsed.to_string() == id);
    valid
        .then_some(id)
        .ok_or_else(|| crate::error::Error::bad("Invalid ID"))
}

/// Whether something with this ID exists already, visible to the user or not.
pub async fn id_taken(conn: &mut Conn, table: &'static str, id: &str) -> Result<bool> {
    let sql = format!("SELECT COUNT(*) FROM {table} WHERE id = $1");
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_one(conn)
        .await?;
    Ok(count > 0)
}

/// When something happened according to a client that may have been offline.
pub fn happened(at: Option<i64>) -> i64 {
    let now = now();
    at.map_or(now, |at| at.clamp(now - 365 * DAY_MS, now))
}

/// The same for something from another app or server, which can be long ago.
pub fn happened_ever(at: Option<i64>) -> i64 {
    let now = now();
    at.map_or(now, |at| at.clamp(0, now))
}

/// Current time in unix milliseconds.
pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;
