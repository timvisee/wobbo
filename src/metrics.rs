//! Numbers for Prometheus, for those who set a token. They are only about the
//! server, and quick to find as they are asked for all the time.

use axum::{
    extract::State,
    http::{HeaderMap, header},
    response::IntoResponse,
};

use crate::{
    App, auth,
    error::{Error, Result},
};

pub async fn show(State(app): State<App>, headers: HeaderMap) -> Result<impl IntoResponse> {
    // Like it doesn't exist, unless it's turned on.
    let token = app.config.metrics_token.as_deref();
    let token = token.ok_or_else(Error::not_found)?;
    let given = headers.get(header::AUTHORIZATION);
    let given = given.and_then(|value| value.to_str().ok()?.strip_prefix("Bearer "));
    // Hashes, so that the time this takes says nothing about the token.
    if given.map(auth::hash_token) != Some(auth::hash_token(token)) {
        return Err(Error::unauthorized("This needs the token for metrics"));
    }

    let accounts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&app.db)
        .await?;
    let waiting: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM webhook_deliveries WHERE finished_at IS NULL")
            .fetch_one(&app.db)
            .await?;
    let jobs: Vec<(String, i64, i64)> = sqlx::query_as(
        "SELECT name, failed, finished_at FROM jobs WHERE finished_at IS NOT NULL ORDER BY name",
    )
    .fetch_all(&app.db)
    .await?;

    let mut text = String::new();
    let mut add = |name: &str, help: &str, values: Vec<(String, i64)>| {
        text += &format!("# HELP wobbo_{name} {help}\n# TYPE wobbo_{name} gauge\n");
        for (labels, value) in values {
            text += &format!("wobbo_{name}{labels} {value}\n");
        }
    };
    let plain = |value| vec![(String::new(), value)];
    let version = format!("{{version=\"{}\"}}", env!("CARGO_PKG_VERSION"));
    add("info", "The version.", vec![(version, 1)]);
    add(
        "start_time_seconds",
        "When the server started.",
        plain(app.started_at / 1000),
    );
    if let Some(bytes) = memory_bytes() {
        add("memory_bytes", "Memory that the server uses.", plain(bytes));
    }
    let bytes = app.database_bytes().await?;
    add("database_bytes", "Size of the database.", plain(bytes));
    add("accounts", "Number of accounts.", plain(accounts));
    add(
        "webhook_deliveries_waiting",
        "Webhook deliveries that still have to be sent.",
        plain(waiting),
    );
    let of_jobs = |value: fn(&(String, i64, i64)) -> i64| {
        let jobs = jobs.iter();
        jobs.map(|job| (format!("{{job=\"{}\"}}", job.0), value(job)))
            .collect()
    };
    add(
        "job_failed",
        "Whether the last run failed, such as of the backup.",
        of_jobs(|job| job.1),
    );
    add(
        "job_finished_time_seconds",
        "When the last run finished.",
        of_jobs(|job| job.2 / 1000),
    );
    let kind = "text/plain; version=0.0.4; charset=utf-8";
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, text))
}

/// Only known on Linux.
fn memory_bytes() -> Option<i64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))?;
    let kilobytes: i64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kilobytes * 1024)
}
