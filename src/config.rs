//! Configuration from environment variables. See `.env.example` for docs.

use anyhow::{Context, Result, bail};

#[derive(Clone, Debug)]
pub struct Config {
    pub listen: String,
    pub database_url: String,
    /// Public base URL without trailing slash.
    pub public_url: String,
    pub open_signup: bool,
    pub password_login: bool,
    pub oidc: Option<OidcConfig>,
}

#[derive(Clone, Debug)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    /// Label for the login button.
    pub name: String,
    /// Create an account for unknown users signing in through the provider.
    pub auto_register: bool,
    /// Attach the identity to an existing account with the same email.
    pub link_by_email: bool,
}

/// Read a variable. `<name>_FILE` may point to a file instead, for secrets.
fn var(name: &str) -> Result<Option<String>> {
    let name = format!("WOBBO_{name}");
    if let Ok(path) = std::env::var(format!("{name}_FILE")) {
        let value = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read {name}_FILE at {path}"))?;
        return Ok(Some(value.trim().to_owned()));
    }
    Ok(std::env::var(&name).ok().filter(|v| !v.is_empty()))
}

fn flag(name: &str, default: bool) -> Result<bool> {
    match var(name)?.as_deref() {
        None => Ok(default),
        Some("true" | "1" | "yes") => Ok(true),
        Some("false" | "0" | "no") => Ok(false),
        Some(other) => bail!("WOBBO_{name} must be true or false, not {other:?}"),
    }
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let listen = var("LISTEN")?.unwrap_or_else(|| "127.0.0.1:8080".into());
        let oidc = match var("OIDC_ISSUER")? {
            None => None,
            Some(issuer) => Some(OidcConfig {
                issuer,
                client_id: var("OIDC_CLIENT_ID")?.context("WOBBO_OIDC_CLIENT_ID is required")?,
                client_secret: var("OIDC_CLIENT_SECRET")?
                    .context("WOBBO_OIDC_CLIENT_SECRET is required")?,
                name: var("OIDC_NAME")?.unwrap_or_else(|| "single sign-on".into()),
                auto_register: flag("OIDC_AUTO_REGISTER", true)?,
                link_by_email: flag("OIDC_LINK_BY_EMAIL", false)?,
            }),
        };
        let config = Self {
            database_url: var("DATABASE_URL")?
                .unwrap_or_else(|| "sqlite://wobbo.db?mode=rwc".into()),
            public_url: var("PUBLIC_URL")?
                .unwrap_or_else(|| "http://localhost:8080".into())
                .trim_end_matches('/')
                .to_owned(),
            open_signup: flag("OPEN_SIGNUP", false)?,
            password_login: flag("PASSWORD_LOGIN", true)?,
            listen,
            oidc,
        };
        if !config.password_login && config.oidc.is_none() {
            bail!("WOBBO_PASSWORD_LOGIN=false requires single sign-on to be configured");
        }
        Ok(config)
    }

    pub fn secure_cookies(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}
