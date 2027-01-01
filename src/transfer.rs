//! Copies everything to another database, such as from SQLite to PostgreSQL, or
//! from PostgreSQL to a file as backup.
//!
//! The tables, columns and references are read from a new database with all
//! migrations, so this doesn't need changes when those are added.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};
use futures_util::TryStreamExt;
use sqlx::{AssertSqlSafe, Column as _, Row, any::AnyRow};

use crate::db::{self, Conn, Db};

/// Triggers write here. It's only used within a transaction, so always empty.
const TRANSIENT: &str = "task_changes";
/// How many rows to add at once. Databases limit the values in a query.
const ROWS: usize = 100;
/// The same for pictures, as all of these are in memory.
const PICTURES: usize = 5;

struct Table {
    name: String,
    columns: Vec<Column>,
    /// Tables that must be there first.
    needs: Vec<String>,
}

struct Column {
    name: String,
    number: bool,
    required: bool,
    key: bool,
    /// Refers to a row in the same table, which may come later.
    own: bool,
}

/// Copy everything into an empty database, and return how many rows each table
/// has. The database that it comes from doesn't change.
pub async fn copy(from: &str, to: &str) -> Result<Vec<(String, i64)>> {
    let (source, upgraded) = open_source(from).await?;
    let copied = copy_to(&source, from.starts_with("postgres"), to).await;
    source.close().await;
    drop(upgraded);
    copied
}

/// Replace everything in a database by what is in a backup. That happens at once,
/// so nothing changes when it fails. A server can be running. What was there is
/// saved in another file first, and nobody can change anything after that.
pub async fn restore(file: &Path, target: &Db, url: &str, keep: Option<&Path>) -> Result<()> {
    let (source, upgraded) = open_source(&address(file)?).await?;
    let restored = replace(&source, target, url, keep).await;
    source.close().await;
    drop(upgraded);
    restored
}

async fn replace(source: &Db, target: &Db, url: &str, keep: Option<&Path>) -> Result<()> {
    if url.starts_with("postgres") {
        let keep = keep.map(|file| (target, file));
        let replaces = Replaces {
            postgres: true,
            keep,
        };
        copy_from(source, false, &mut *target.acquire().await?, Some(replaces)).await?;
    } else if db::can_share(target).await {
        // One connection blocks changes by others, and the other one reads meanwhile.
        // The server has only one, with which people can still look around.
        let own = with_mode(url, "rw", true);
        let (writer, reader) = (db::open(&own).await?, db::open(&own).await?);
        let replaces = Replaces {
            postgres: false,
            keep: keep.map(|file| (&reader, file)),
        };
        let mut conn = writer.acquire().await?;
        let copied = copy_from(source, false, &mut conn, Some(replaces)).await;
        drop(conn);
        writer.close().await;
        reader.close().await;
        copied?;
    } else {
        // Nothing else in the server gets to the database while we have this.
        let mut conn = target.acquire().await?;
        if let Some(file) = keep {
            let part = unfinished(file);
            let saved = copy_file(&mut conn, &part).await;
            finish(saved, &part, file)
                .await
                .context("what is there now couldn't be saved first")?;
        }
        let replaces = Replaces {
            postgres: false,
            keep: None,
        };
        copy_from(source, false, &mut conn, Some(replaces)).await?;
    }
    Ok(())
}

/// Something that is there already, and is replaced.
struct Replaces<'a> {
    postgres: bool,
    /// Where to save it first, and a connection to read it with.
    keep: Option<(&'a Db, &'a Path)>,
}

/// Save what is there now. The file only gets its name once it's complete.
async fn keep_copy(reader: &Db, postgres: bool, file: &Path) -> Result<()> {
    let part = unfinished(file);
    let saved = if postgres {
        create(&part)?;
        // This is part of another copy, so it needs a place of its own.
        Box::pin(copy_to(reader, true, &address(&part)?))
            .await
            .map(drop)
    } else {
        copy_file(&mut *reader.acquire().await?, &part).await
    };
    finish(saved, &part, file).await
}

/// What a file is called until it's complete.
pub fn unfinished(file: &Path) -> PathBuf {
    let mut part = file.as_os_str().to_owned();
    part.push(".unfinished");
    part.into()
}

async fn finish(saved: Result<()>, part: &Path, file: &Path) -> Result<()> {
    if saved.is_err() {
        tokio::fs::remove_file(part).await.ok();
        return saved;
    }
    tokio::fs::rename(part, file).await?;
    Ok(())
}

/// How many accounts and tasks a backup has. Fails when it can't be put back.
pub async fn inspect(file: &Path) -> Result<(i64, i64)> {
    ensure!(file.is_file(), "there is no backup at {}", file.display());
    let (source, upgraded) = open_source(&address(file)?).await?;
    let counts = count(&source).await;
    source.close().await;
    drop(upgraded);
    counts
}

/// Whether someone is an administrator in a backup, and can sign in there.
pub async fn has_admin(file: &Path, id: &str) -> Result<bool> {
    let (source, upgraded) = open_source(&address(file)?).await?;
    let sql = "SELECT COUNT(*) FROM users WHERE id = $1 AND is_admin = 1 AND disabled = 0";
    let found: Result<i64, _> = sqlx::query_scalar(sql).bind(id).fetch_one(&source).await;
    source.close().await;
    drop(upgraded);
    Ok(found? > 0)
}

/// How many accounts and tasks there are.
pub async fn count(db: &Db) -> Result<(i64, i64)> {
    let sql = "SELECT (SELECT COUNT(*) FROM users), (SELECT COUNT(*) FROM tasks)";
    Ok(sqlx::query_as(sql).fetch_one(db).await?)
}

/// Open a database to copy from. An older one is upgraded in a copy.
async fn open_source(from: &str) -> Result<(Db, Option<Temporary>)> {
    let readable = with_mode(from, "ro", true);
    let mut source = db::open(&readable)
        .await
        .context("can't open the database to copy from")?;
    if from.starts_with("sqlite:")
        && versions(&mut *source.acquire().await?).await.is_err()
        && !db::has_log(from)
    {
        // SQLite wants to write next to it, which isn't possible everywhere. Nobody
        // else uses it, or there would be a log.
        source.close().await;
        source = db::open(&format!("{readable}&immutable=1")).await?;
    }
    let mut upgraded = None;
    if from.starts_with("sqlite:") && is_older(&source).await? {
        // Such as a backup from before an upgrade.
        let copy = Temporary::new();
        copy_file(&mut *source.acquire().await?, &copy.0).await?;
        source.close().await;
        source = db::open(&address(&copy.0)?).await?;
        db::migrate(&source).await?;
        upgraded = Some(copy);
    }
    check_version(&mut *source.acquire().await?).await?;
    Ok((source, upgraded))
}

/// Write a copy to a new file with an SQLite database, also while others use it.
pub async fn back_up(db: &Db, url: &str, file: &Path) -> Result<()> {
    if url.starts_with("postgres") {
        create(file)?;
        copy_to(db, true, &address(file)?).await?;
        Ok(())
    } else if db::can_share(db).await {
        // With a connection of its own, as the server has only one.
        let own = db::open(&with_mode(url, "rw", true)).await?;
        let copied = copy_file(&mut *own.acquire().await?, file).await;
        own.close().await;
        copied
    } else {
        copy_file(&mut *db.acquire().await?, file).await
    }
}

/// Make an empty file. A database has everything of everyone, so only its owner
/// can read it from the start.
pub fn create(file: &Path) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = std::fs::OpenOptions::new();
    let options = options.write(true).create_new(true).mode(0o600);
    (options.open(file)).with_context(|| format!("can't write to {}", file.display()))?;
    Ok(())
}

/// Copy an SQLite database to a new file. That has everything that was saved until
/// now, also what is still in the log next to the database.
async fn copy_file(conn: &mut Conn, file: &Path) -> Result<()> {
    create(file)?;
    sqlx::query("VACUUM INTO $1")
        .bind(file.to_str().context("this path can't be used")?)
        .execute(conn)
        .await?;
    Ok(())
}

/// The address of a file with an SQLite database.
fn address(file: &Path) -> Result<String> {
    let path = std::path::absolute(file)?;
    let path = path.to_str().context("this path can't be used")?;
    let mut url = "sqlite://".to_owned();
    for letter in path.chars() {
        match letter {
            '%' | '?' | '#' => url.push_str(&format!("%{:02X}", letter as u32)),
            letter => url.push(letter),
        }
    }
    Ok(url + "?mode=rwc")
}

/// A database that is gone when we're done with it.
struct Temporary(PathBuf);

impl Temporary {
    fn new() -> Self {
        let name = format!("wobbo-{}.db", uuid::Uuid::new_v4());
        Self(std::env::temp_dir().join(name))
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).ok();
    }
}

/// Copy to another database, which has to be empty.
async fn copy_to(source: &Db, postgres: bool, to: &str) -> Result<Vec<(String, i64)>> {
    check_version(&mut *source.acquire().await?).await?;
    let place = db::open(&with_mode(to, "rwc", false))
        .await
        .context("can't open the database to copy to")?;
    db::migrate(&place).await?;
    let copied = copy_from(source, postgres, &mut *place.acquire().await?, None).await?;
    // Everything is in its file after this.
    place.close().await;
    Ok(copied)
}

/// Copy to a database of this version. It has to be empty, unless this replaces
/// what is there.
async fn copy_from(
    source: &Db,
    postgres: bool,
    place: &mut Conn,
    replaces: Option<Replaces<'_>>,
) -> Result<Vec<(String, i64)>> {
    let mut source = source.begin().await?;
    if postgres {
        // See the same data all the time, also when a server is still running.
        // Nobody has to wait for this.
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *source)
            .await?;
    }
    check_version(&mut source).await?;
    let tables = tables().await?;

    let mut target = sqlx::Connection::begin(place).await?;
    match &replaces {
        // A server that is running can't change anything until this is done.
        Some(Replaces { postgres: true, .. }) => {
            let names: Vec<_> = tables.iter().map(|table| table.name.as_str()).collect();
            let sql = format!(
                "LOCK TABLE {}, {TRANSIENT} IN EXCLUSIVE MODE",
                names.join(", ")
            );
            // Or both wait for each other, when someone is halfway a change.
            db::wait_to_write(&mut target).await?;
            run(&mut target, sql).await?;
        }
        // Here that goes from the first change.
        Some(_) => run(&mut target, format!("DELETE FROM {TRANSIENT}")).await?,
        None => {
            let accounts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
                .fetch_one(&mut *target)
                .await?;
            ensure!(
                accounts == 0,
                "the database to copy to has accounts already, use an empty one"
            );
        }
    }
    if let Some((reader, file)) = replaces.as_ref().and_then(|replaces| replaces.keep) {
        // Others still see everything as it was, without what is done here.
        let postgres = replaces.as_ref().is_some_and(|replaces| replaces.postgres);
        keep_copy(reader, postgres, file)
            .await
            .context("what is there now couldn't be saved first")?;
    }
    // Migrations and a server without accounts leave some options behind.
    for table in tables.iter().rev() {
        run(&mut target, format!("DELETE FROM {}", table.name)).await?;
    }
    let mut copied = vec![];
    for table in &tables {
        let count = copy_table(&mut source, &mut target, table)
            .await
            .with_context(|| format!("failed to copy {}", table.name))?;
        copied.push((table.name.clone(), count));
    }
    // Copying is no reason to send webhooks.
    run(&mut target, format!("DELETE FROM {TRANSIENT}")).await?;
    for (name, count) in &copied {
        for (place, conn) in [("source", &mut source), ("copy", &mut target)] {
            let sql = AssertSqlSafe(format!("SELECT COUNT(*) FROM {name}"));
            let found: i64 = sqlx::query_scalar(sql).fetch_one(&mut **conn).await?;
            ensure!(
                found == *count,
                "copied {count} rows of {name}, but the {place} has {found}"
            );
        }
    }
    if replaces.is_some() {
        // A backup is made by a job, which isn't done yet in there.
        run(
            &mut target,
            "DELETE FROM jobs WHERE finished_at IS NULL".into(),
        )
        .await?;
        sqlx::query("UPDATE server_options SET restored_at = $1")
            .bind(db::now())
            .execute(&mut *target)
            .await?;
    }
    target.commit().await?;
    Ok(copied)
}

/// The same address with a mode for SQLite.
fn with_mode(url: &str, mode: &str, replace: bool) -> String {
    if !url.starts_with("sqlite:") || url.contains(":memory:") {
        return url.to_owned();
    }
    let (path, options) = url.split_once('?').unwrap_or((url, ""));
    let (modes, mut options): (Vec<&str>, Vec<&str>) = options
        .split('&')
        .filter(|option| !option.is_empty())
        .partition(|option| option.starts_with("mode="));
    let mode = format!("mode={mode}");
    match modes.first() {
        Some(chosen) if !replace => options.push(chosen),
        _ => options.push(&mode),
    }
    format!("{path}?{}", options.join("&"))
}

async fn run(conn: &mut Conn, sql: String) -> Result<()> {
    sqlx::query(AssertSqlSafe(sql)).execute(conn).await?;
    Ok(())
}

async fn versions(source: &mut Conn) -> Result<Vec<i64>> {
    sqlx::query_scalar("SELECT version FROM _sqlx_migrations ORDER BY version")
        .fetch_all(source)
        .await
        .context("the database to copy from is not one of Wobbo")
}

fn known_versions() -> Vec<i64> {
    db::MIGRATOR.iter().map(|one| one.version).collect()
}

async fn is_older(source: &Db) -> Result<bool> {
    let (versions, known) = (
        versions(&mut *source.acquire().await?).await?,
        known_versions(),
    );
    Ok(versions.len() < known.len() && known.starts_with(&versions))
}

/// Migrating it here would change the source.
async fn check_version(source: &mut Conn) -> Result<()> {
    let (versions, known) = (versions(source).await?, known_versions());
    ensure!(
        versions.iter().all(|version| known.contains(version)),
        "the database to copy from was used by a newer version of Wobbo, use that"
    );
    ensure!(
        versions == known,
        "the database to copy from belongs to an older version, start the server with it once to upgrade it"
    );
    Ok(())
}

/// All tables, with those that others refer to first.
async fn tables() -> Result<Vec<Table>> {
    let new = db::open("sqlite::memory:").await?;
    db::migrate(&new).await?;
    let mut conn = new.acquire().await?;
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table'
         AND name NOT LIKE 'sqlite%' AND name NOT IN ('_sqlx_migrations', $1) ORDER BY name",
    )
    .bind(TRANSIENT)
    .fetch_all(&mut *conn)
    .await?;
    let mut waiting = vec![];
    for name in names {
        let references: Vec<(String, String)> =
            sqlx::query_as("SELECT \"table\", \"from\" FROM pragma_foreign_key_list($1)")
                .bind(&name)
                .fetch_all(&mut *conn)
                .await?;
        let columns: Vec<(String, String, i64, i64)> =
            sqlx::query_as("SELECT name, type, \"notnull\", pk FROM pragma_table_info($1)")
                .bind(&name)
                .fetch_all(&mut *conn)
                .await?;
        let mut table = Table {
            columns: vec![],
            needs: vec![],
            name,
        };
        for (column, kind, required, key) in columns {
            table.columns.push(Column {
                number: match kind.as_str() {
                    "BIGINT" => true,
                    "TEXT" => false,
                    _ => bail!("can't copy {}.{column}, which is {kind}", table.name),
                },
                required: required != 0,
                key: key != 0,
                own: (references.iter()).any(|(to, from)| *to == table.name && *from == column),
                name: column,
            });
        }
        let others = references.into_iter().map(|(to, _)| to);
        table.needs = others.filter(|to| *to != table.name).collect();
        waiting.push(table);
    }
    let mut ordered: Vec<Table> = vec![];
    while !waiting.is_empty() {
        let is_ready = |table: &Table| {
            let mut needs = table.needs.iter();
            needs.all(|name| ordered.iter().any(|table| table.name == *name))
        };
        let (ready, rest): (Vec<_>, Vec<_>) = waiting.into_iter().partition(is_ready);
        ensure!(!ready.is_empty(), "tables refer to each other");
        ordered.extend(ready);
        waiting = rest;
    }
    Ok(ordered)
}

async fn copy_table(source: &mut Conn, target: &mut Conn, table: &Table) -> Result<i64> {
    let names = table.columns.iter().map(|column| quoted(&column.name));
    let names = names.collect::<Vec<_>>().join(", ");
    let sql = format!("SELECT {names} FROM {}", table.name);
    let insert = format!("INSERT INTO {} ({names})", table.name);
    let mut rows = sqlx::query(AssertSqlSafe(sql))
        .fetch(&mut *source)
        .try_chunks(match table.name.as_str() {
            "project_images" => PICTURES,
            _ => ROWS,
        });
    let mut count = 0;
    while let Some(rows) = rows.try_next().await? {
        count += rows.len() as i64;
        // Numbered here, as sqlx doesn't know which database it's for.
        let mut at = 0;
        let values = rows.iter().map(|_| {
            let values = table.columns.iter().map(|column| {
                if column.own && !column.required {
                    return "NULL".to_owned();
                }
                at += 1;
                format!("${at}")
            });
            format!("({})", values.collect::<Vec<_>>().join(", "))
        });
        let values = values.collect::<Vec<_>>().join(", ");
        let mut query = sqlx::query(AssertSqlSafe(format!("{insert} VALUES {values}")));
        for row in &rows {
            for (i, column) in table.columns.iter().enumerate() {
                query = if column.own && !column.required {
                    query
                } else if column.number {
                    query.bind(row.get::<Option<i64>, _>(i))
                } else {
                    query.bind(row.get::<Option<String>, _>(i))
                };
            }
        }
        query.execute(&mut *target).await?;
    }
    drop(rows);
    for column in table.columns.iter().filter(|c| c.own && !c.required) {
        connect_rows(source, target, table, column).await?;
    }
    Ok(count)
}

/// Fill in a column that refers to the same table, once all rows are there.
async fn connect_rows(
    source: &mut Conn,
    target: &mut Conn,
    table: &Table,
    column: &Column,
) -> Result<()> {
    let keys: Vec<_> = table.columns.iter().filter(|column| column.key).collect();
    ensure!(!keys.is_empty(), "it has no primary key");
    let (name, own) = (&table.name, quoted(&column.name));
    let selected = keys.iter().map(|key| quoted(&key.name));
    let selected = selected.collect::<Vec<_>>().join(", ");
    let sql = format!("SELECT {own}, {selected} FROM {name} WHERE {own} IS NOT NULL");
    let conditions = keys.iter().enumerate();
    let conditions = conditions.map(|(i, key)| format!("{} = ${}", quoted(&key.name), i + 2));
    let conditions = conditions.collect::<Vec<_>>().join(" AND ");
    let update = format!("UPDATE {name} SET {own} = $1 WHERE {conditions}");
    let mut rows = sqlx::query(AssertSqlSafe(sql)).fetch(source);
    while let Some(row) = rows.try_next().await? {
        let mut query = sqlx::query(AssertSqlSafe(update.clone()));
        for (i, column) in [column].iter().chain(&keys).enumerate() {
            query = if column.number {
                query.bind(row.get::<Option<i64>, _>(i))
            } else {
                query.bind(row.get::<Option<String>, _>(i))
            };
        }
        query.execute(&mut *target).await?;
    }
    Ok(())
}

fn quoted(name: &str) -> String {
    format!("\"{name}\"")
}

/// Every row of every table as text, to compare databases with in tests.
pub async fn dump(url: &str) -> Result<Vec<(String, Vec<String>)>> {
    let db = db::open(&with_mode(url, "ro", true)).await?;
    let mut all = vec![];
    for table in tables().await? {
        let names = table.columns.iter().map(|column| quoted(&column.name));
        let names = names.collect::<Vec<_>>().join(", ");
        let sql = format!("SELECT {names} FROM {}", table.name);
        let show = |row: AnyRow| {
            let values = table.columns.iter().enumerate().map(|(i, column)| {
                let value = if column.number {
                    format!("{:?}", row.get::<Option<i64>, _>(i))
                } else {
                    format!("{:?}", row.get::<Option<String>, _>(i))
                };
                format!("{}={value}", row.column(i).name())
            });
            values.collect::<Vec<_>>().join(" ")
        };
        let rows = sqlx::query(AssertSqlSafe(sql)).fetch_all(&db).await?;
        let mut rows: Vec<_> = rows.into_iter().map(show).collect();
        rows.sort();
        all.push((table.name.clone(), rows));
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_the_mode() {
        let source = |url| with_mode(url, "ro", true);
        assert_eq!(source("sqlite://a.db?mode=rwc"), "sqlite://a.db?mode=ro");
        assert_eq!(source("sqlite://a.db"), "sqlite://a.db?mode=ro");
        assert_eq!(source("postgres://a/b?c=d"), "postgres://a/b?c=d");
        let target = |url| with_mode(url, "rwc", false);
        assert_eq!(target("sqlite://a.db"), "sqlite://a.db?mode=rwc");
        assert_eq!(target("sqlite://a.db?mode=rw"), "sqlite://a.db?mode=rw");
        let file = address(Path::new("/srv/my data/100%?.db")).unwrap();
        assert_eq!(file, "sqlite:///srv/my data/100%25%3F.db?mode=rwc");
    }
}
