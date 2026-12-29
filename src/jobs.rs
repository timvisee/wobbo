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
    webhooks,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Job {
    CleanUp,
    Backup,
    Optimize,
    Webhooks,
}

impl Job {
    const ALL: [Self; 4] = [Self::CleanUp, Self::Backup, Self::Optimize, Self::Webhooks];

    pub fn name(self) -> &'static str {
        match self {
            Self::CleanUp => "clean-up",
            Self::Backup => "backup",
            Self::Optimize => "optimize",
            Self::Webhooks => "webhooks",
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
    let path = path.trim_start_matches("sqlite:").trim_start_matches("//");
    let name = Path::new(path).file_stem().and_then(|name| name.to_str());
    let name = name.unwrap_or("database").chars().map(|letter| {
        let is_plain = letter.is_ascii_alphanumeric() || "-_".contains(letter);
        if is_plain { letter } else { '_' }
    });
    format!("backup-{}-", name.collect::<String>())
}

/// Only files that we named, as there may be others in the same place.
fn is_backup(name: &str, prefix: &str) -> bool {
    let middle = name
        .strip_prefix(prefix)
        .and_then(|name| name.strip_suffix(".db"));
    middle.is_some_and(|text| {
        text.len() == 15
            && text.bytes().enumerate().all(|(i, byte)| match i {
                8 => byte == b'-',
                _ => byte.is_ascii_digit(),
            })
    })
}

/// The backups in a directory, the latest first.
async fn backups_in(dir: &Path, prefix: &str) -> anyhow::Result<Vec<Backup>> {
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
        if is_backup(&name, prefix) && info.is_file() {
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
    /// Where backups go. PostgreSQL has its own tools for those.
    fn backup_dir(&self) -> Option<&PathBuf> {
        let is_sqlite = self.config.database_url.starts_with("sqlite:");
        self.config.backup_dir.as_ref().filter(|_| is_sqlite)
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

    pub fn backup_path(&self, name: &str) -> Result<PathBuf> {
        let dir = self
            .backup_dir()
            .filter(|_| is_backup(name, &self.backup_prefix()));
        Ok(dir.ok_or_else(Error::not_found)?.join(name))
    }

    /// Run what is due, until the server stops.
    pub async fn run_jobs(self) {
        let mut often = tokio::time::interval(Duration::from_secs(10 * 60));
        while !self.shutdown.is_cancelled() {
            tokio::select! {
                _ = self.shutdown.cancelled() => return,
                _ = often.tick() => {}
            }
            if let Err(error) = self.run_due_jobs().await {
                tracing::warn!("failed to run jobs: {error:?}");
            }
        }
    }

    pub async fn run_due_jobs(&self) -> Result<()> {
        let options = self.options();
        if options.maintenance {
            return Ok(());
        }
        let runs = self.last_runs().await?;
        let days = [(Job::CleanUp, 1), (Job::Backup, options.backup_days)];
        for (job, days) in days {
            // A bit less, or it would be a little later every time.
            let before = now() - days * DAY_MS + 15 * 60_000;
            let last = runs.iter().find(|run| run.name == job.name());
            let is_due = last.is_none_or(|run| {
                // Also when the server stopped halfway, or its clock was ahead.
                run.finished_at.is_none() || run.started_at < before || run.started_at > now()
            });
            if days > 0 && is_due && self.is_available(job) {
                self.run_job(job).await?;
            }
        }
        Ok(())
    }

    fn is_available(&self, job: Job) -> bool {
        job != Job::Backup || self.backup_dir().is_some()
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
        Ok(json!({ "jobs": jobs, "backups": self.backups().await? }))
    }

    /// Start a job, without waiting for it.
    pub fn start_job(&self, job: Job) -> Result<()> {
        if !self.is_available(job) {
            return Err(Error::bad("This isn't available on this server"));
        }
        let guard = self.reserve(job)?;
        let app = self.clone();
        tokio::spawn(async move {
            if let Err(error) = app.run_reserved(job, guard).await {
                tracing::warn!("failed to run {}: {error:?}", job.name());
            }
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
            return Err(Error::conflict("This is running already"));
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
        };
        let failed = result.is_err();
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
            ("DELETE FROM sessions WHERE expires_at < $1", now),
            ("DELETE FROM password_resets WHERE expires_at < $1", now),
            ("DELETE FROM oidc_flows WHERE expires_at < $1", now),
            (
                "DELETE FROM invites WHERE expires_at < $1 OR uses >= max_uses",
                now,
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
        Ok(match count {
            0 => "There was nothing to remove".into(),
            1 => "Removed 1 old item".into(),
            count => format!("Removed {count} old items"),
        })
    }

    /// Make a backup, and delete those that are too many.
    async fn back_up(&self) -> anyhow::Result<String> {
        let dir = self.backup_dir().context("there is no place for backups")?;
        if !dir.exists() {
            tokio::fs::create_dir_all(dir)
                .await
                .with_context(|| format!("failed to create {}", dir.display()))?;
            only_for_owner(dir, 0o700)?;
        }
        let prefix = self.backup_prefix();
        let name = format!("{prefix}{}.db", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
        let path = dir.join(&name);
        ensure!(!path.exists(), "there is a backup of this moment already");
        // Only gets its name once it's complete, also when the server stops.
        let part = dir.join(format!("{prefix}unfinished"));
        if part.exists() {
            tokio::fs::remove_file(&part).await?;
        }
        self.backup(part.to_str().context("this path can't be used")?)
            .await?;
        only_for_owner(&part, 0o600)?;
        tokio::fs::rename(&part, &path).await?;
        let backups = backups_in(dir, &prefix).await?;
        for old in backups.iter().skip(self.options().keep_backups as usize) {
            tokio::fs::remove_file(dir.join(&old.name)).await?;
        }
        Ok(format!("Saved {name}"))
    }

    /// Make the database smaller, and queries faster.
    async fn optimize(&self) -> anyhow::Result<String> {
        let before = self.database_bytes().await?;
        // Not possible as part of a transaction.
        sqlx::raw_sql("VACUUM").execute(&self.db).await?;
        sqlx::raw_sql("ANALYZE").execute(&self.db).await?;
        let saved = before - self.database_bytes().await?;
        Ok(if saved >= 100_000 {
            format!("Freed {:.1} MB", saved as f64 / 1e6)
        } else {
            "The database was compact already".into()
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

/// It has everything of everyone.
fn only_for_owner(path: &Path, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_touches_its_own_files() {
        let prefix = prefix_for("sqlite:///srv/my data/to.do.db?mode=rwc");
        assert_eq!(prefix, "backup-to_do-");
        assert_eq!(prefix_for("sqlite:home.db"), "backup-home-");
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
        }
    }
}
