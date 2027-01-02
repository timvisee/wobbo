//! Work that happens in the background now and then. Administrators can also
//! start it themselves.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context, ensure};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    App, activity,
    db::{DAY_MS, Flag, now},
    error::{Error, Result},
    notices, preview, webhooks,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    CleanUp,
    Backup,
    Optimize,
    Webhooks,
    Sync,
}

impl Job {
    const ALL: [Self; 5] = [
        Self::CleanUp,
        Self::Backup,
        Self::Optimize,
        Self::Webhooks,
        Self::Sync,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::CleanUp => "clean-up",
            Self::Backup => "backup",
            Self::Optimize => "optimize",
            Self::Webhooks => "webhooks",
            Self::Sync => "sync",
        }
    }

    pub fn find(name: &str) -> Result<Self> {
        let job = Self::ALL.into_iter().find(|job| job.name() == name);
        job.ok_or_else(Error::not_found)
    }
}

/// The jobs that run at the moment.
#[derive(Clone, Default)]
pub struct Running(Arc<Mutex<HashSet<Job>>>);

struct Guard(Running, Job);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.0.lock().unwrap().remove(&self.1);
    }
}

#[derive(sqlx::FromRow)]
struct LastRun {
    name: String,
    started_at: i64,
    finished_at: Option<i64>,
    #[sqlx(try_from = "i64")]
    failed: Flag,
    message: String,
}

#[derive(Serialize)]
pub struct Backup {
    pub name: String,
    pub bytes: u64,
    pub at: i64,
}

/// How the names of our own backups start. Other servers may keep theirs in the
/// same place, so this has the name of the database.
fn prefix_for(database_url: &str) -> String {
    let path = database_url.split('?').next().unwrap_or_default();
    let path = match path.split_once("://") {
        // Only what comes after the host, as there is a password before it.
        Some(("postgres" | "postgresql", rest)) => {
            rest.split_once('/').map_or("", |(_, name)| name)
        }
        _ => path.trim_start_matches("sqlite:").trim_start_matches("//"),
    };
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    let name = name.unwrap_or("database").chars().map(|letter| {
        let is_plain = letter.is_ascii_alphanumeric() || "-_".contains(letter);
        if is_plain { letter } else { '_' }
    });
    format!("backup-{}-", name.collect::<String>())
}

/// Only files that we named, as there may be others in the same place.
fn is_backup(name: &str, prefix: &str) -> bool {
    has_time(name, prefix, 15)
}

/// What was there before a backup was restored. Those are never deleted by
/// themselves, and have milliseconds in their name.
fn is_kept(name: &str, prefix: &str) -> bool {
    has_time(name, &kept_prefix(prefix), 19)
}

fn kept_prefix(prefix: &str) -> String {
    prefix.replacen("backup-", "before-restore-", 1)
}

fn has_time(name: &str, prefix: &str, length: usize) -> bool {
    let middle = name
        .strip_prefix(prefix)
        .and_then(|name| name.strip_suffix(".db"));
    middle.is_some_and(|text| {
        text.len() == length
            && text.bytes().enumerate().all(|(i, byte)| match i {
                8 | 15 => byte == b'-',
                _ => byte.is_ascii_digit(),
            })
    })
}

/// The backups in a directory, the latest first.
async fn backups_in(dir: &Path, prefix: &str) -> anyhow::Result<Vec<Backup>> {
    files_in(dir, |name| is_backup(name, prefix)).await
}

async fn files_in(dir: &Path, wanted: impl Fn(&str) -> bool) -> anyhow::Result<Vec<Backup>> {
    let mut entries = match tokio::fs::read_dir(dir).await {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        entries => entries?,
    };
    let mut backups = vec![];
    while let Some(entry) = entries.next_entry().await? {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let info = entry.metadata().await?;
        if wanted(&name) && info.is_file() {
            let at = info.modified()?.duration_since(std::time::UNIX_EPOCH)?;
            backups.push(Backup {
                name,
                bytes: info.len(),
                at: at.as_millis() as i64,
            });
        }
    }
    backups.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(backups)
}

impl App {
    pub fn backup_dir(&self) -> Option<&PathBuf> {
        self.config.backup_dir.as_ref()
    }

    fn backup_prefix(&self) -> String {
        prefix_for(&self.config.database_url)
    }

    pub async fn backups(&self) -> Result<Vec<Backup>> {
        match self.backup_dir() {
            Some(dir) => Ok(backups_in(dir, &self.backup_prefix()).await?),
            None => Ok(vec![]),
        }
    }

    /// What was there before restoring a backup, the latest first.
    async fn kept(&self) -> Result<Vec<Backup>> {
        let prefix = self.backup_prefix();
        match self.backup_dir() {
            Some(dir) => Ok(files_in(dir, |name| is_kept(name, &prefix)).await?),
            None => Ok(vec![]),
        }
    }

    /// The name of a new one of those.
    pub fn kept_name(&self) -> String {
        let time = chrono::Utc::now().format("%Y%m%d-%H%M%S-%3f");
        format!("{}{time}.db", kept_prefix(&self.backup_prefix()))
    }

    pub fn backup_path(&self, name: &str) -> Result<PathBuf> {
        let prefix = self.backup_prefix();
        let dir = self
            .backup_dir()
            .filter(|_| is_backup(name, &prefix) || is_kept(name, &prefix));
        Ok(dir.ok_or_else(Error::not_found)?.join(name))
    }

    /// Run what is due, until the server stops.
    pub async fn run_jobs(self) {
        let mut often = tokio::time::interval(Duration::from_secs(10 * 60));
        let mut every_minute = tokio::time::interval(Duration::from_secs(60));
        while !self.shutdown.is_cancelled() {
            tokio::select! {
                _ = self.shutdown.cancelled() => return,
                _ = every_minute.tick() => {
                    if !self.options().maintenance && let Err(error) = self.end_demos().await {
                        tracing::warn!("failed to delete demo accounts: {error:?}");
                    }
                    continue;
                }
                _ = often.tick() => {}
            }
            if let Err(error) = self.run_due_jobs().await {
                tracing::warn!("failed to run jobs: {error:?}");
            }
            preview::tidy(&self).await;
            self.look_for_problems().await;
        }
    }

    pub async fn run_due_jobs(&self) -> Result<()> {
        let options = self.options();
        if options.maintenance {
            return Ok(());
        }
        let runs = self.last_runs().await?;
        let days = [(Job::CleanUp, 1), (Job::Backup, options.backup_days)];
        // They can be lost with a container, or be somewhere else before.
        let no_backups = self.backups().await.is_ok_and(|found| found.is_empty());
        for (job, days) in days {
            // A bit less, or it would be a little later every time.
            let before = now() - days * DAY_MS + 15 * 60_000;
            let last = runs.iter().find(|run| run.name == job.name());
            let is_due = last.is_none_or(|run| {
                // Also when the server stopped halfway, or its clock was ahead.
                run.finished_at.is_none()
                    || run.started_at < before
                    || run.started_at > now()
                    || (run.failed.0 && run.started_at < now() - DAY_MS / 24)
                    || (job == Job::Backup && !run.failed.0 && no_backups)
            });
            if days > 0 && is_due && self.is_available(job) {
                self.run_job(job).await?;
            }
        }
        Ok(())
    }

    async fn look_for_problems(&self) {
        if let Err(error) = self.check_problems().await {
            tracing::warn!("failed to look for problems: {error:?}");
        }
    }

    fn is_available(&self, job: Job) -> bool {
        match job {
            Job::Backup => self.backup_dir().is_some(),
            Job::Sync => self.options().account_sync,
            _ => true,
        }
    }

    async fn last_runs(&self) -> Result<Vec<LastRun>> {
        Ok(sqlx::query_as("SELECT * FROM jobs")
            .fetch_all(&self.db)
            .await?)
    }

    pub async fn describe_jobs(&self) -> Result<Value> {
        let runs = self.last_runs().await?;
        let running = self.jobs.0.lock().unwrap().clone();
        let options = self.options();
        let jobs = Job::ALL.map(|job| {
            let last = runs.iter().find(|run| run.name == job.name());
            json!({
                "name": job.name(),
                "available": self.is_available(job),
                "running": running.contains(&job),
                "every_days": match job {
                    Job::CleanUp => 1,
                    Job::Backup => options.backup_days,
                    _ => 0,
                },
                "last": last.map(|run| json!({
                    "started_at": run.started_at,
                    "finished_at": run.finished_at,
                    "failed": run.failed,
                    "message": run.message,
                })),
            })
        });
        // When these can't be read, making one fails too, which says why.
        let backups = self.backups().await.unwrap_or_default();
        let kept = self.kept().await.unwrap_or_default();
        Ok(json!({ "jobs": jobs, "backups": backups, "before_restore": kept }))
    }

    /// Start a job, without waiting for it.
    pub fn start_job(&self, job: Job) -> Result<()> {
        if !self.is_available(job) {
            return Err(Error::bad("This isn't available on this server"));
        }
        if job == Job::Sync && self.options().maintenance {
            return Err(Error::bad("Syncing is paused during maintenance"));
        }
        let guard = self.reserve(job)?;
        let app = self.clone();
        tokio::spawn(async move {
            if let Err(error) = app.run_reserved(job, guard).await {
                tracing::warn!("failed to run {}: {error:?}", job.name());
            }
            app.look_for_problems().await;
        });
        Ok(())
    }

    pub async fn run_job(&self, job: Job) -> Result<()> {
        // Someone started it at this very moment.
        let Ok(guard) = self.reserve(job) else {
            return Ok(());
        };
        self.run_reserved(job, guard).await
    }

    fn reserve(&self, job: Job) -> Result<Guard> {
        if !self.jobs.0.lock().unwrap().insert(job) {
            return Err(Error::conflict("This is already running"));
        }
        Ok(Guard(self.jobs.clone(), job))
    }

    async fn run_reserved(&self, job: Job, _guard: Guard) -> Result<()> {
        sqlx::query(
            "INSERT INTO jobs (name, started_at, finished_at, failed, message)
             VALUES ($1, $2, NULL, 0, '')
             ON CONFLICT (name) DO UPDATE
             SET started_at = excluded.started_at, finished_at = NULL, failed = 0, message = ''",
        )
        .bind(job.name())
        .bind(now())
        .execute(&self.db)
        .await?;
        let result = match job {
            Job::CleanUp => self.clean_up().await,
            Job::Backup => self.back_up().await,
            Job::Optimize => self.optimize().await,
            Job::Webhooks => self.retry_webhooks().await,
            Job::Sync => self.sync_all().await,
        };
        let failed = result.is_err();
        if let Ok(message) = &result {
            tracing::info!("{}: {message}", job.name());
        }
        let message = result.unwrap_or_else(|error| {
            tracing::warn!("{} failed: {error:#}", job.name());
            format!("{error:#}")
        });
        sqlx::query("UPDATE jobs SET finished_at = $1, failed = $2, message = $3 WHERE name = $4")
            .bind(now())
            .bind(failed as i64)
            .bind(message)
            .bind(job.name())
            .execute(&self.db)
            .await?;
        Ok(())
    }

    /// Delete what is no longer needed.
    pub async fn clean_up(&self) -> anyhow::Result<String> {
        let (now, options) = (now(), self.options());
        let activity_since = now - options.keep_activity_days * DAY_MS;
        let mut count = 0;
        for (sql, before) in [
            (
                "DELETE FROM deleted_tasks WHERE deleted_at < $1",
                options.deleted_before(),
            ),
            (
                "DELETE FROM webhook_deliveries WHERE created_at < $1",
                now - webhooks::KEEP_DELIVERIES_MS,
            ),
            (
                "DELETE FROM api_requests WHERE created_at < $1",
                now - DAY_MS,
            ),
            // By then nothing asks about them anymore.
            (
                "DELETE FROM notify_reminded WHERE at < $1",
                now - 3 * DAY_MS,
            ),
            (
                "DELETE FROM sync_feed WHERE seq < $1",
                now - crate::sync::server::KEEP_MS,
            ),
            (
                "DELETE FROM sync_done WHERE at < $1",
                now - crate::sync::server::KEEP_MS,
            ),
            ("DELETE FROM notices WHERE at < $1", now - notices::KEEP_MS),
            ("DELETE FROM sessions WHERE expires_at < $1", now),
            ("DELETE FROM password_resets WHERE expires_at < $1", now),
            ("DELETE FROM email_confirmations WHERE expires_at < $1", now),
            ("DELETE FROM oidc_flows WHERE expires_at < $1", now),
            (
                "DELETE FROM invites WHERE expires_at < $1 OR uses >= max_uses",
                now,
            ),
            ("DELETE FROM demo_codes WHERE expires_at < $1", now),
            (
                "DELETE FROM audit_log WHERE by_demo = 1 AND at < $1",
                now - crate::demo_accounts::KEEP_LOG_MS,
            ),
            (
                "DELETE FROM audit_log WHERE at < $1",
                now - options.keep_log_days * DAY_MS,
            ),
        ] {
            let done = sqlx::query(sql).bind(before).execute(&self.db).await?;
            count += done.rows_affected();
        }
        count += activity::clean_up(&self.db, options.deleted_before(), activity_since).await?;
        // These also go by themselves, more often than this.
        count += match self.end_demos().await {
            Ok(ended) => ended,
            Err(error) => anyhow::bail!("failed to delete demo accounts: {error:?}"),
        };
        count += preview::tidy(self).await;
        Ok(match count {
            0 => "There was nothing to remove".into(),
            1 => "Removed 1 old item".into(),
            count => format!("Removed {count} old items"),
        })
    }

    /// The place for backups, which is there after this.
    pub async fn make_backup_dir(&self) -> anyhow::Result<Option<&PathBuf>> {
        let Some(dir) = self.backup_dir() else {
            return Ok(None);
        };
        if !dir.exists() {
            tokio::fs::create_dir_all(dir)
                .await
                .with_context(|| format!("failed to create {}", dir.display()))?;
            // It has everything of everyone.
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
        Ok(Some(dir))
    }

    /// Make a backup, and delete those that are too many.
    async fn back_up(&self) -> anyhow::Result<String> {
        let dir = (self.make_backup_dir().await?).context("there is no place for backups")?;
        let prefix = self.backup_prefix();
        let named = |at: chrono::DateTime<chrono::Utc>| {
            format!("{prefix}{}.db", at.format("%Y%m%d-%H%M%S"))
        };
        let name = named(chrono::Utc::now());
        let path = dir.join(&name);
        ensure!(!path.exists(), "there is a backup of this moment already");
        let since = self.database_since().await?;
        // Only gets its name once it's complete, also when the server stops.
        let part = dir.join(format!("{prefix}unfinished"));
        self.write_backup(&part).await?;
        tokio::fs::rename(&part, &path).await?;
        let backups = backups_in(dir, &prefix).await?;
        // Older ones are of another database, such as the broken one that this
        // replaces. They may be needed to restore it.
        // By name, as the time of a file changes when someone copies it.
        let since = named(chrono::DateTime::from_timestamp_millis(since).unwrap_or_default());
        let ours = |backup: &&Backup| backup.name >= since;
        let keep = self.options().keep_backups as usize;
        for old in backups.iter().skip(keep).filter(ours) {
            tokio::fs::remove_file(dir.join(&old.name)).await?;
        }
        Ok(format!("Saved {name}"))
    }

    /// When this database was first used. Kept apart, as the first accounts can be deleted.
    async fn database_since(&self) -> anyhow::Result<i64> {
        let known: Option<String> =
            sqlx::query_scalar("SELECT value FROM server_options WHERE id = 2")
                .fetch_optional(&self.db)
                .await?;
        if let Some(since) = known.and_then(|known| known.parse().ok()) {
            return Ok(since);
        }
        let first: Option<i64> = sqlx::query_scalar("SELECT MIN(created_at) FROM users")
            .fetch_one(&self.db)
            .await?;
        let since = first.unwrap_or_else(now);
        sqlx::query("INSERT INTO server_options (id, value) VALUES (2, $1) ON CONFLICT (id) DO UPDATE SET value = excluded.value")
            .bind(since.to_string())
            .execute(&self.db)
            .await?;
        Ok(since)
    }

    /// Make the database smaller, and queries faster.
    async fn optimize(&self) -> anyhow::Result<String> {
        let before = self.database_bytes().await?;
        // Not possible as part of a transaction.
        sqlx::raw_sql("VACUUM").execute(&self.db).await?;
        sqlx::raw_sql("ANALYZE").execute(&self.db).await?;
        if self.config.database_url.starts_with("sqlite:") {
            // All of it went through the file next to the database.
            sqlx::raw_sql("PRAGMA wal_checkpoint(TRUNCATE)")
                .execute(&self.db)
                .await?;
        }
        let saved = before - self.database_bytes().await?;
        Ok(if saved >= 100_000 {
            format!("Freed {:.1} MB", saved as f64 / 1e6)
        } else {
            "The database was already compact".into()
        })
    }

    pub async fn database_bytes(&self) -> anyhow::Result<i64> {
        let sql = if self.config.database_url.starts_with("sqlite:") {
            "SELECT CAST(page_count * page_size AS BIGINT) FROM pragma_page_count(), pragma_page_size()"
        } else {
            "SELECT pg_database_size(current_database())"
        };
        Ok(sqlx::query_scalar(sql).fetch_one(&self.db).await?)
    }

    /// What is free and in total, in bytes, on the disk with the least room of those
    /// that we write to. None when there is no such disk.
    pub fn disk_space(&self) -> Option<(u64, u64)> {
        // Another database is elsewhere, but its backups can be here.
        let database = self.config.database_url.strip_prefix("sqlite:");
        let path = database.map(|url| url.split('?').next().unwrap_or_default());
        let path = path.map(|path| Path::new(path.trim_start_matches("//")));
        if path.is_some_and(|path| path.starts_with(":memory:")) {
            return None;
        }
        let dir = path.map(|path| match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        });
        // The place for backups only exists after the first one.
        let dirs = [dir, self.backup_dir().map(PathBuf::as_path)];
        dirs.into_iter().flatten().filter_map(space_in).min()
    }

    /// Send what is waiting right away.
    async fn retry_webhooks(&self) -> anyhow::Result<String> {
        let done = sqlx::query(
            "UPDATE webhook_deliveries SET next_at = $1 WHERE finished_at IS NULL AND next_at > $1",
        )
        .bind(now())
        .execute(&self.db)
        .await?;
        self.webhooks.wake();
        Ok(match done.rows_affected() {
            0 => "Nothing was waiting".into(),
            count => format!("Trying {count} again"),
        })
    }
}

/// What is free for us and in total, in bytes, on the disk that has this path.
fn space_in(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the path ends with a zero, and this fills all of it when it succeeds.
    let info = unsafe {
        if libc::statvfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
            return None;
        }
        info.assume_init()
    };
    #[allow(clippy::unnecessary_cast)]
    let (size, free, total) = (
        info.f_frsize as u64,
        info.f_bavail as u64,
        info.f_blocks as u64,
    );
    Some((size * free, size * total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_room_on_a_disk() {
        let (free, total) = space_in(Path::new(".")).unwrap();
        assert!(free <= total && total > 1_000_000);
        assert_eq!(space_in(Path::new("/does/not/exist")), None);
    }

    #[test]
    fn only_touches_its_own_files() {
        let prefix = prefix_for("sqlite:///srv/my data/to.do.db?mode=rwc");
        assert_eq!(prefix, "backup-to_do-");
        assert_eq!(prefix_for("sqlite:home.db"), "backup-home-");
        let postgres = |end| prefix_for(&format!("postgres://me:secret@db{end}"));
        assert_eq!(postgres("/wobbo?sslmode=disable"), "backup-wobbo-");
        assert_eq!(postgres(""), "backup-database-");
        assert_eq!(postgres("/"), "backup-database-");
        let kept = "before-restore-to_do-20261229-153000-123.db";
        assert!(is_kept(kept, &prefix) && !is_backup(kept, &prefix));
        assert!(is_backup("backup-to_do-20261229-153000.db", &prefix));
        for other in [
            "backup.db",
            "backup-20261229-153000.db",
            "backup-home-20261229-153000.db",
            "backup-to_do-2-20261229-153000.db",
            "wobbo-20261229-153000.db",
            "backup-to_do-20261229-1530.db",
            "../backup-to_do-20261229-153000.db",
            "backup-to_do-20261229-153000.db.old",
        ] {
            assert!(!is_backup(other, &prefix), "{other}");
            assert!(!is_kept(other, &prefix), "{other}");
        }
    }
}
