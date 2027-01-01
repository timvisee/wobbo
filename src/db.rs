//! Database access. All SQL is written in the subset shared by PostgreSQL and
//! SQLite, so one set of queries and migrations serves both.

use std::{
    path::PathBuf,
    str::FromStr,
    time::{Duration, Instant},
};

use anyhow::{Result, anyhow, bail};
use serde::Serialize;
use sqlx::{
    Connection,
    any::AnyPoolOptions,
    migrate::{MigrateError, Migrator},
    sqlite::SqliteConnectOptions,
};

pub type Db = sqlx::AnyPool;
pub type Conn = sqlx::AnyConnection;

pub static MIGRATOR: Migrator = sqlx::migrate!();

/// How long to wait for a database that isn't there yet. It may start at the
/// same time, or be busy with recovering after a crash.
const PATIENCE: Duration = Duration::from_secs(60);

pub async fn connect(url: &str) -> Result<Db> {
    let db = open(url).await?;
    migrate(&db).await?;
    crate::changes::install(&db, url.starts_with("postgres"))
        .await
        .map_err(|error| explain(error, url))?;
    crate::sync::server::prepare(&db)
        .await
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    Ok(db)
}

/// Connect without changing anything.
pub async fn open(url: &str) -> Result<Db> {
    sqlx::any::install_default_drivers();
    let options = if url.starts_with("sqlite:") {
        create_file(url);
        // A single connection serializes writers, which avoids SQLITE_BUSY, and
        // keeps in-memory databases alive.
        AnyPoolOptions::new()
            .max_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            // Everyone waits for a backup, which takes a while on a slow disk.
            .acquire_timeout(PATIENCE * 2)
            .after_connect(|conn, _| {
                Box::pin(async move {
                    // The same for a backup by another process.
                    let wait = PATIENCE.as_millis() * 2;
                    let sql = sqlx::AssertSqlSafe(format!("PRAGMA busy_timeout = {wait}"));
                    sqlx::query(sql).execute(conn).await?;
                    Ok(())
                })
            })
    } else if url.starts_with("postgres:") || url.starts_with("postgresql:") {
        wait_for(url).await?;
        AnyPoolOptions::new()
            .max_connections(20)
            // Long enough when it's busy, and people don't wait forever when
            // it's gone.
            .acquire_timeout(Duration::from_secs(10))
            // Compiling a query only pays off when it takes seconds. Ours are short,
            // while this takes up to half a second.
            .after_connect(|conn, _| {
                Box::pin(async move {
                    sqlx::query("SET jit = off").execute(conn).await?;
                    Ok(())
                })
            })
    } else {
        bail!("the address of the database must start with postgres:// or sqlite://");
    };
    options
        .connect(url)
        .await
        .map_err(|error| explain(error.into(), url))
}

/// The file of an SQLite database that may be created, when it isn't there yet.
fn missing_file(url: &str) -> Option<PathBuf> {
    let options = SqliteConnectOptions::from_str(url).ok()?;
    let file = options.get_filename();
    (!url.contains(":memory:") && !url.contains("mode=memory") && !file.exists())
        .then(|| file.to_owned())
}

/// Only its owner can read a new database, as it has everything of everyone. If
/// this doesn't work, connecting tells what is wrong.
fn create_file(url: &str) {
    if url.contains("mode=rwc")
        && let Some(file) = missing_file(url)
    {
        crate::transfer::create(&file).ok();
    }
}

/// Commands that change or save something need the database of the server.
/// Without this they would create a new one, and seem to work.
pub fn require_existing(url: &str) -> Result<()> {
    if url.starts_with("sqlite:")
        && let Some(file) = missing_file(url)
    {
        bail!(
            "there is no database at {}. Run this in the directory that the server runs in, \
             and with the same settings",
            std::path::absolute(&file).unwrap_or(file).display()
        );
    }
    Ok(())
}

pub async fn migrate(db: &Db) -> Result<()> {
    MIGRATOR.run(db).await.map_err(|error| match error {
        MigrateError::VersionMissing(_) => anyhow!(
            "the database was used by a newer version of Wobbo, use that or put back a backup"
        ),
        error => anyhow!(error).context("failed to migrate the database"),
    })
}

/// Wait until PostgreSQL accepts connections.
async fn wait_for(url: &str) -> Result<()> {
    let start = Instant::now();
    loop {
        let attempt = tokio::time::timeout(Duration::from_secs(10), Conn::connect(url)).await;
        let error = match attempt {
            Ok(Ok(conn)) => {
                conn.close().await.ok();
                return Ok(());
            }
            Ok(Err(error)) if !may_pass(&error) => return Err(explain(error.into(), url)),
            Ok(Err(error)) => anyhow!(error),
            Err(_) => anyhow!("it doesn't answer"),
        };
        if start.elapsed() > PATIENCE {
            return Err(error.context("can't reach the database, is it running?"));
        }
        tracing::warn!("can't reach the database yet, trying again: {error:#}");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Whether trying again can help. A wrong password stays wrong.
fn may_pass(error: &sqlx::Error) -> bool {
    match error {
        sqlx::Error::Io(_) => true,
        // Starting, stopping, or too many connections.
        sqlx::Error::Database(error) => {
            let code = error.code().unwrap_or_default();
            code.starts_with("57P") || code == "53300"
        }
        _ => false,
    }
}

/// Say what to do about it. Never mentions the address, which has a password.
fn explain(error: anyhow::Error, url: &str) -> anyhow::Error {
    let Some(path) = url.strip_prefix("sqlite:") else {
        return error.context(
            "failed to connect to the database, check WOBBO_DATABASE_URL. \
             Special characters in a password have to be percent-encoded, such as %40 for @",
        );
    };
    let path = path.strip_prefix("//").unwrap_or(path);
    let path = path.split('?').next().unwrap_or_default();
    if !url.contains("mode=rwc") && missing_file(url).is_some() {
        let advice = match url.contains("mode=ro") {
            true => "",
            false => ". Add ?mode=rwc to the address to create it",
        };
        return error.context(format!("there is no database at {path}{advice}"));
    }
    error.context(format!(
        "can't use the database {path}. Its directory must exist, \
         and the server must be allowed to write there"
    ))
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
