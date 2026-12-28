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
        AnyPoolOptions::new().max_connections(10)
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

/// Current time in unix milliseconds.
pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub const DAY_MS: i64 = 24 * 60 * 60 * 1000;
