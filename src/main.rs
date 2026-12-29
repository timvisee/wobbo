use std::{net::SocketAddr, time::Duration};

use anyhow::{Context, Result, bail};
use wobbo::{App, config::Config};
use tokio::signal::unix::{SignalKind, signal};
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

Configuration is read from environment variables and .env, see .env.example.";

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] | ["serve"] => serve().await,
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
        ["help" | "-h" | "--help"] => {
            println!("{USAGE}");
            Ok(())
        }
        _ => bail!("{USAGE}"),
    }
}

async fn serve() -> Result<()> {
    let app = App::new(Config::from_env()?).await?;
    let listen = &app.config.listen;
    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .with_context(|| format!("failed to listen on {listen}"))?;
    tracing::info!("listening on {listen}, open {}", app.config.public_url);

    let shutdown = app.shutdown.clone();
    let mut terminate = signal(SignalKind::terminate())?;
    tokio::spawn({
        let shutdown = shutdown.clone();
        async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = terminate.recv() => {}
            }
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
    // A backup that is halfway is of no use, but don't wait forever.
    tokio::time::timeout(Duration::from_secs(5), jobs)
        .await
        .ok();
    Ok(())
}
