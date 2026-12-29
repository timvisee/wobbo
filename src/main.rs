use std::{io::ErrorKind, net::SocketAddr, time::Duration};

use anyhow::{Context, Result, anyhow, bail};
use wobbo::{App, config::Config};
use tokio::signal::unix::{SignalKind, signal};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;

const USAGE: &str = "\
Usage: wobbo [command]

Commands:
  serve                   Run the server (default)
  reset-password <email>  Print a link to choose a new password
  make-admin <email>      Make someone administrator, and enable their account
  maintenance on [message], maintenance off
                          Close the server for everyone but administrators
  demo [password]         Fill an empty database with examples to try things out
  backup <file>           Copy an SQLite database to a new file
  copy-database <from> <to>
                          Copy everything to an empty database, to change between
                          SQLite and PostgreSQL. Takes addresses of databases

Configuration is read from environment variables and .env, see .env.example.";

#[tokio::main]
async fn main() -> Result<()> {
    let env = dotenvy::dotenv();
    let chosen = std::env::var("RUST_LOG").unwrap_or_default();
    let filter = match chosen.as_str() {
        "" => EnvFilter::new("info"),
        level => EnvFilter::try_new(level).context("RUST_LOG must be a level, such as info")?,
    };
    tracing_subscriber::fmt().with_env_filter(filter).init();
    match env {
        Err(error) if !error.not_found() => {
            // The error itself has the line, which can be a secret.
            bail!(
                "can't read .env: {}",
                match error {
                    dotenvy::Error::LineParse(_, at) => {
                        format!(
                            "there is a mistake in a line, at character {}. Text with spaces needs quotes",
                            at + 1
                        )
                    }
                    other => other.to_string(),
                }
            );
        }
        _ => {}
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["serve"] => {
            // From the start, as it can wait for the database for a while.
            let stop = CancellationToken::new();
            stop_on_signal(stop.clone())?;
            tokio::select! {
                app = async { App::new(Config::from_env()?).await } => serve(app?, stop).await,
                _ = stop.cancelled() => Ok(()),
            }
        }
        ["reset-password", email] => {
            let app = App::new(Config::from_env()?).await?;
            println!("{}", app.password_reset_link(email).await?);
            Ok(())
        }
        ["make-admin", email] => {
            App::new(Config::from_env()?)
                .await?
                .make_admin(email)
                .await?;
            println!("{email} is an administrator now");
            Ok(())
        }
        ["maintenance", "on", ref message @ ..] => {
            let app = App::new(Config::from_env()?).await?;
            app.set_maintenance(true, &message.join(" ")).await?;
            println!("The server is closed, also when it's running already");
            Ok(())
        }
        ["maintenance", "off"] => {
            let app = App::new(Config::from_env()?).await?;
            app.set_maintenance(false, "").await?;
            println!("The server is open again");
            Ok(())
        }
        ["demo", ref password @ ..] if password.len() < 2 => {
            let app = App::new(Config::from_env()?).await?;
            // Not a fixed one, as the server may be open to others.
            let password = (password.first()).map_or_else(
                || uuid::Uuid::new_v4().to_string(),
                |chosen| chosen.to_string(),
            );
            println!("Adding examples…");
            let people = app.demo(&password).await?;
            println!("Added examples. Sign in with one of these:");
            for email in people {
                println!("  {email}  {password}");
            }
            Ok(())
        }
        ["backup", file] => {
            App::new(Config::from_env()?).await?.backup(file).await?;
            println!("Saved a copy to {file}");
            Ok(())
        }
        ["copy-database", from, to] => {
            let copied = wobbo::transfer::copy(from, to).await?;
            for (table, count) in &copied {
                println!("{count:>9}  {table}");
            }
            println!("Copied everything. Set WOBBO_DATABASE_URL to the new database to use it");
            Ok(())
        }
        ["help" | "-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

fn stop_on_signal(stop: CancellationToken) -> Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::spawn(async move {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        tracing::info!("stopping");
        stop.cancel();
    });
    Ok(())
}

async fn serve(app: App, stop: CancellationToken) -> Result<()> {
    let listen = &app.config.listen;
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .map_err(|error| {
            let hint = match error.kind() {
                ErrorKind::AddrInUse => "something else uses this port, choose another one",
                ErrorKind::PermissionDenied => "ports below 1024 need extra permissions",
                _ => "it must be an address and port, such as 127.0.0.1:8080",
            };
            anyhow!(error).context(format!("can't listen on WOBBO_LISTEN={listen}, {hint}"))
        })?;
    tracing::info!("listening on {listen}, open {}", app.config.public_url);
    if app.config.smtp.is_some() && app.config.public_url.contains("://localhost") {
        tracing::warn!("set WOBBO_PUBLIC_URL, or links in emails only work on this machine");
    }

    let shutdown = app.shutdown.clone();
    tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            stop.cancelled().await;
            shutdown.cancel();
        }
    });
    tokio::spawn({
        let app = app.clone();
        async move {
            // They can also be changed from the command line.
            let mut often = tokio::time::interval(Duration::from_secs(3));
            loop {
                often.tick().await;
                if let Err(error) = app.refresh_options().await {
                    tracing::warn!("failed to read the options: {error:?}");
                }
            }
        }
    });
    let jobs = tokio::spawn(app.clone().run_jobs());
    let webhooks = tokio::spawn(app.clone().send_webhooks());
    let notifications = tokio::spawn(app.clone().send_notifications());
    let service = app
        .router()
        .into_make_service_with_connect_info::<SocketAddr>();
    let server =
        axum::serve(listener, service).with_graceful_shutdown(shutdown.clone().cancelled_owned());
    tokio::select! {
        result = server => result?,
        // Don't wait forever on slow clients.
        _ = async { shutdown.cancelled().await; tokio::time::sleep(Duration::from_secs(5)).await } => {}
    }
    // Finishes what is being sent, which has a time limit.
    webhooks.await.ok();
    notifications.await.ok();
    // A backup that is halfway is of no use, but don't wait forever.
    tokio::time::timeout(Duration::from_secs(5), jobs)
        .await
        .ok();
    Ok(())
}
