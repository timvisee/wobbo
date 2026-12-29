//! Configuration from environment variables. See `.env.example` for docs.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Config {
    pub listen: String,
    pub database_url: String,
    /// Public base URL without trailing slash.
    pub public_url: String,
    pub open_signup: bool,
    pub password_login: bool,
    /// How long people stay signed in.
    pub session_days: i64,
    pub webhooks: Webhooks,
    /// Where backups go, only for SQLite.
    pub backup_dir: Option<PathBuf>,
    pub oidc: Option<OidcConfig>,
}

/// Who can have webhooks for addresses on the network of the server. Everyone
/// can use public ones, unless these are off.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Webhooks {
    Off,
    /// Nobody.
    Public,
    Admins,
    Everyone,
}

#[derive(Clone, Debug)]
pub struct OidcConfig {
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    /// What people know the provider as.
    pub name: String,
    /// Text on the sign in button.
    pub button: String,
    /// Go to the provider right away, without showing the sign in page.
    pub auto_redirect: bool,
    /// Where to go after signing out, to sign out there too.
    pub logout_url: Option<String>,
    pub scopes: Vec<String>,
    /// Claim with the groups of a user. Dots lead to a nested one.
    pub groups_claim: String,
    /// Only members of these, or of an admin group, can sign in. Empty for all.
    pub allowed_groups: Vec<String>,
    /// Members are administrator, others are not. Empty to not manage this.
    pub admin_groups: Vec<String>,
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

/// A list separated by commas, as names of groups can contain spaces.
fn list(name: &str) -> Result<Vec<String>> {
    let text = var(name)?.unwrap_or_default();
    let items = text.split(',').map(str::trim).filter(|v| !v.is_empty());
    let items: Vec<_> = items.map(str::to_owned).collect();
    // Otherwise a mistake here could let everyone in.
    if items.is_empty() && !text.is_empty() {
        bail!("WOBBO_{name} has no names in it");
    }
    Ok(items)
}

fn flag(name: &str, default: bool) -> Result<bool> {
    match var(name)?.as_deref() {
        None => Ok(default),
        Some("true" | "1" | "yes") => Ok(true),
        Some("false" | "0" | "no") => Ok(false),
        Some(other) => bail!("WOBBO_{name} must be true or false, not {other:?}"),
    }
}

/// A place for backups in the directory of an SQLite database.
fn next_to(database_url: &str) -> Option<PathBuf> {
    let path = database_url.strip_prefix("sqlite:")?;
    let path = path.strip_prefix("//").unwrap_or(path);
    let (path, options) = path.split_once('?').unwrap_or((path, ""));
    if path == ":memory:" || path.is_empty() || options.contains("mode=memory") {
        return None;
    }
    Some(Path::new(path).parent()?.join("backups"))
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let listen = var("LISTEN")?.unwrap_or_else(|| "127.0.0.1:8080".into());
        let oidc = match var("OIDC_ISSUER")? {
            None => None,
            Some(issuer) => Some(OidcConfig::from_env(issuer)?),
        };
        let session_days = match var("SESSION_DAYS")? {
            None => 90,
            Some(days) => days
                .parse()
                .ok()
                .filter(|days| (1..=3650).contains(days))
                .context("WOBBO_SESSION_DAYS must be a number of days, up to 3650")?,
        };
        let webhooks = match var("WEBHOOKS")?.as_deref() {
            None | Some("admins") => Webhooks::Admins,
            Some("everyone") => Webhooks::Everyone,
            Some("public") => Webhooks::Public,
            Some("off") => Webhooks::Off,
            Some(other) => {
                bail!("WOBBO_WEBHOOKS must be admins, everyone, public or off, not {other:?}")
            }
        };
        let database_url =
            var("DATABASE_URL")?.unwrap_or_else(|| "sqlite://wobbo.db?mode=rwc".into());
        let config = Self {
            backup_dir: match var("BACKUP_DIR")? {
                Some(dir) => Some(dir.into()),
                None => next_to(&database_url),
            },
            database_url,
            public_url: var("PUBLIC_URL")?
                .unwrap_or_else(|| "http://localhost:8080".into())
                .trim_end_matches('/')
                .to_owned(),
            open_signup: flag("OPEN_SIGNUP", false)?,
            password_login: flag("PASSWORD_LOGIN", true)?,
            session_days,
            webhooks,
            listen,
            oidc,
        };
        if !config.password_login && config.oidc.is_none() {
            bail!("WOBBO_PASSWORD_LOGIN=false requires single sign-on to be configured");
        }
        if config.password_login && config.oidc.as_ref().is_some_and(|o| o.auto_redirect) {
            bail!("WOBBO_OIDC_AUTO_REDIRECT=true requires WOBBO_PASSWORD_LOGIN=false");
        }
        Ok(config)
    }

    /// Whether groups at the provider decide who is administrator.
    pub fn admin_by_group(&self) -> bool {
        (self.oidc.as_ref()).is_some_and(|oidc| !oidc.admin_groups.is_empty())
    }

    pub fn secure_cookies(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}

impl OidcConfig {
    fn from_env(issuer: String) -> Result<Self> {
        let name = var("OIDC_NAME")?.unwrap_or_else(|| "single sign-on".into());
        let allowed_groups = list("OIDC_ALLOWED_GROUPS")?;
        let admin_groups = list("OIDC_ADMIN_GROUPS")?;
        let scopes = match var("OIDC_SCOPES")? {
            Some(scopes) => scopes.split_whitespace().map(str::to_owned).collect(),
            None => {
                let mut scopes = vec!["profile".to_owned(), "email".to_owned()];
                // Some providers refuse scopes that they don't know.
                if !(allowed_groups.is_empty() && admin_groups.is_empty()) {
                    scopes.push("groups".to_owned());
                }
                scopes
            }
        };
        Ok(Self {
            issuer,
            client_id: var("OIDC_CLIENT_ID")?.context("WOBBO_OIDC_CLIENT_ID is required")?,
            client_secret: var("OIDC_CLIENT_SECRET")?
                .context("WOBBO_OIDC_CLIENT_SECRET is required")?,
            button: var("OIDC_BUTTON")?.unwrap_or_else(|| format!("Continue with {name}")),
            name,
            auto_redirect: flag("OIDC_AUTO_REDIRECT", false)?,
            logout_url: var("OIDC_LOGOUT_URL")?,
            scopes,
            groups_claim: var("OIDC_GROUPS_CLAIM")?.unwrap_or_else(|| "groups".into()),
            allowed_groups,
            admin_groups,
            auto_register: flag("OIDC_AUTO_REGISTER", true)?,
            link_by_email: flag("OIDC_LINK_BY_EMAIL", false)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_go_next_to_the_database() {
        let place = |url| next_to(url).map(|path| path.to_str().unwrap().to_owned());
        assert_eq!(
            place("sqlite://data/a.db?mode=rwc").unwrap(),
            "data/backups"
        );
        assert_eq!(place("sqlite:///srv/a.db").unwrap(), "/srv/backups");
        assert_eq!(place("sqlite://a.db").unwrap(), "backups");
        assert_eq!(place("sqlite::memory:"), None);
        assert_eq!(place("postgres://localhost/a"), None);
    }
}
