use std::{
    io::{ErrorKind, IsTerminal, Write},
    net::SocketAddr,
    path::Path,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, bail};
use tokio::{
    signal::unix::{SignalKind, signal},
    time::MissedTickBehavior,
};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;
use wobbo::{App, config::Config};

const USAGE: &str = "\
Usage: wobbo [command]

Commands:
  serve                   Run the server (default)
  reset-password <email>  Print a link to choose a new password
  clear-two-step <email>  Let someone sign in with only their password again
  make-admin <email>      Make someone administrator, and enable their account
  maintenance on [message], maintenance off
                          Close the server for everyone but administrators
  demo [password]         Fill an empty database with examples to try things out
  backup <file>           Save a copy of everything in a new file, also while the
                          server runs. This is an SQLite database
  restore <file> [--yes]  Replace everything by what is in a backup, also while the
                          server runs. Keeps a copy of what was there. Backups
                          that the server made go by their name too
  copy-database <from> <to>
                          Copy everything to an empty database, to change
                          between SQLite and PostgreSQL.
                          Takes addresses, such as sqlite://backup.db
  version                 Show the version
  help                    Show this

Configuration is read from environment variables and .env, see .env.example.";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    // These also work when the configuration doesn't.
    match args[..] {
        ["help"] => {
            println!("{USAGE}");
            return Ok(());
        }
        // Also after a command, which would take it for a file or password.
        _ if args.iter().any(|arg| ["-h", "--help"].contains(arg)) => {
            println!("{USAGE}");
            return Ok(());
        }
        ["version" | "-V" | "--version"] => {
            println!("wobbo {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }

    let env = dotenvy::dotenv();
    let chosen = std::env::var("RUST_LOG").unwrap_or_default();
    let filter = match chosen.as_str() {
        // PostgreSQL mentions at every start that a table exists already, and
        // we say it ourselves when the database is gone.
        "" => EnvFilter::new("info,sqlx::postgres::notice=warn,sqlx_core::pool=error"),
        level => EnvFilter::try_new(level).context("RUST_LOG must be a level, such as info")?,
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        // Codes for colors are unreadable in a file or journal.
        .with_ansi(std::io::stdout().is_terminal())
        .init();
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

    match args[..] {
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
            let app = existing().await?;
            println!("{}", app.password_reset_link(email).await?);
            Ok(())
        }
        ["clear-two-step", email] => {
            existing().await?.clear_two_step(email).await?;
            println!("{email} can sign in with only a password now");
            Ok(())
        }
        ["make-admin", email] => {
            existing().await?.make_admin(email).await?;
            println!("{email} is an administrator now");
            Ok(())
        }
        ["maintenance", "on", ref message @ ..] => {
            let app = existing().await?;
            app.set_maintenance(true, &message.join(" ")).await?;
            println!("The server is closed. If it's running, this applies right away");
            Ok(())
        }
        ["maintenance", "off"] => {
            let app = existing().await?;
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
            let app = existing().await?;
            app.backup(Path::new(file)).await?;
            println!("Saved a copy to {file}");
            Ok(())
        }
        ["restore", file] | ["restore", file, "--yes"] => {
            let app = existing().await?;
            let file = app.find_backup(Path::new(file));
            let (people, tasks) = wobbo::transfer::inspect(&file).await?;
            let (people_now, tasks_now) = wobbo::transfer::count(&app.db).await?;
            println!("The backup has {people} accounts and {tasks} tasks");
            if people_now > 0 && args.len() == 2 {
                println!(
                    "It replaces the {people_now} accounts and {tasks_now} tasks that are there now"
                );
                if !std::io::stdin().is_terminal() {
                    bail!("nothing changed, add --yes to go on");
                }
                print!("Type yes to go on: ");
                std::io::stdout().flush()?;
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer)?;
                if answer.trim().to_lowercase() != "yes" {
                    bail!("nothing changed");
                }
            }
            if let Some(kept) = app.restore(&file).await? {
                println!("What was there before is in {}", kept.display());
            }
            println!("Restored the backup. People may have to sign in again");
            app.db.close().await;
            Ok(())
        }
        ["copy-database", from, to] => {
            let copied = wobbo::transfer::copy(from, to).await?;
            for (table, count) in &copied {
                println!("{count:>9}  {table}");
            }
            println!(
                "Copied everything. The server uses it when WOBBO_DATABASE_URL is this database"
            );
            // That isn't in the database itself.
            let synced =
                (copied.iter()).any(|(table, count)| table == "account_syncs" && *count > 0);
            if let Some(file) = wobbo::secret_file(from).filter(|file| synced && file.exists()) {
                println!(
                    "Set WOBBO_SECRET_KEY to what is in {}, unless you set it already. Syncing with other apps stops without it",
                    file.display()
                );
            }
            Ok(())
        }
        [command, ..] => {
            eprintln!("{USAGE}\n");
            if USAGE.contains(&format!("\n  {command} ")) {
                bail!("{command} is used in another way, see above");
            }
            bail!("there is no command {command:?}");
        }
    }
}

/// For commands that are about a server that was started before.
async fn existing() -> Result<App> {
    let config = Config::from_env()?;
    wobbo::db::require_existing(&config.database_url)?;
    App::new(config).await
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
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
        // Someone is in a hurry.
        std::process::exit(1);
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
    let version = env!("CARGO_PKG_VERSION");
    match app.first_steps().await? {
        Some(steps) => {
            tracing::info!("Wobbo {version} listens on {listen}");
            tracing::info!("There are no accounts yet. To set up Wobbo, {steps}");
        }
        None => tracing::info!(
            "Wobbo {version} listens on {listen}, open {}",
            app.config.public_url
        ),
    }
    if app.config.smtp.is_some() && app.config.public_url.contains("://localhost") {
        tracing::warn!("set WOBBO_PUBLIC_URL, or links in emails only work on this machine");
    }

    let shutdown = app.shutdown.clone();
    let db = app.db.clone();
    tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            stop.cancelled().await;
            shutdown.cancel();
        }
    });
    tokio::spawn({
        let (app, shutdown) = (app.clone(), shutdown.clone());
        async move {
            // They can also be changed from the command line.
            let mut often = tokio::time::interval(Duration::from_secs(3));
            often.set_missed_tick_behavior(MissedTickBehavior::Delay);
            // This is also what notices that the database is gone. Say so once.
            let mut works = true;
            loop {
                tokio::select! {
                    _ = often.tick() => {}
                    _ = shutdown.cancelled() => return,
                }
                match app.refresh_options().await {
                    // The database is closed then.
                    _ if shutdown.is_cancelled() => return,
                    Err(error) if works => {
                        works = false;
                        tracing::error!("can't use the database, trying again: {error:?}");
                    }
                    Ok(()) if !works => {
                        works = true;
                        tracing::info!("the database works again");
                    }
                    _ => {}
                }
            }
        }
    });
    let jobs = tokio::spawn(app.clone().run_jobs());
    let webhooks = tokio::spawn(app.clone().send_webhooks());
    let notifications = tokio::spawn(app.clone().send_notifications());
    let syncs = tokio::spawn(app.clone().keep_in_sync());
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
    syncs.await.ok();
    // A backup that is halfway is of no use, but don't wait forever.
    tokio::time::timeout(Duration::from_secs(5), jobs)
        .await
        .ok();
    // With SQLite, everything is in one file after this.
    tokio::time::timeout(Duration::from_secs(5), db.close())
        .await
        .ok();
    Ok(())
}
