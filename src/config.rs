//! Configuration from environment variables. See `.env.example` for docs.

use std::{
    collections::BTreeSet,
    env::VarError,
    net::IpAddr,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use anyhow::{Context, Result, bail};
use ipnet::IpNet;
use lettre::{message::Mailbox, transport::smtp::authentication::Credentials};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Config {
    pub listen: String,
    pub database_url: String,
    /// Public base URL without trailing slash.
    pub public_url: String,
    pub open_signup: bool,
    pub verify_email: bool,
    pub password_login: bool,
    /// How long people stay signed in.
    pub session_days: i64,
    pub webhooks: Webhooks,
    pub proxies: Proxies,
    /// Where backups go. There is none for a database in memory.
    pub backup_dir: Option<PathBuf>,
    /// For what can be made again, such as pictures for links.
    pub cache_dir: Option<PathBuf>,
    /// Who has this can read `/metrics`, which is off without.
    pub metrics_token: Option<String>,
    pub oidc: Option<OidcConfig>,
    /// To send email with.
    pub smtp: Option<SmtpConfig>,
    /// To encrypt keys of other apps with. Without, a file next to the database is used.
    pub secret_key: Option<String>,
    /// The API to sync with. Only differs in tests.
    pub sync_api: String,
    /// Lets visitors open accounts to try things out.
    pub demo: Option<Demo>,
    /// Show only the demo on the sign-in page, unless the address ends with `?sign-in`.
    pub hide_sign_in: bool,
}

/// See `demo_accounts.rs`.
#[derive(Clone, Debug)]
pub struct Demo {
    /// How long an account stays.
    pub hours: i64,
    /// For the made up addresses of the accounts.
    pub email_domain: String,
    /// New accounts in a day, from one address. Zero for no limit.
    pub per_address: u32,
    /// At the same time. Zero for no limit.
    pub max_accounts: i64,
    /// Whether these accounts can make the server send email.
    pub email: bool,
}

#[derive(Clone, Debug)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub security: Security,
    /// Doesn't show the password when it is printed.
    pub login: Option<Credentials>,
    pub from: Mailbox,
    /// For sending one email.
    pub timeout: Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Security {
    Tls,
    Starttls,
    None,
}

/// Who can tell where a request really comes from, with `X-Forwarded-For`.
#[derive(Clone, Debug, PartialEq)]
pub enum Proxies {
    /// Any address that isn't on the internet.
    Private,
    /// Only these.
    Only(Vec<IpNet>),
}

impl Proxies {
    fn parse(text: &str) -> Result<Self> {
        match text.trim() {
            "private" => return Ok(Self::Private),
            "none" => return Ok(Self::Only(vec![])),
            _ => {}
        }
        let parse = |item: &str| {
            let item = item.trim();
            let net = (item.parse().ok()).or_else(|| item.parse::<IpAddr>().ok().map(IpNet::from));
            net.with_context(|| {
                format!(
                    "WOBBO_TRUSTED_PROXIES must be private, none, or addresses and networks \
                     such as 172.18.0.0/16, not {item:?}"
                )
            })
        };
        text.split(',')
            .map(parse)
            .collect::<Result<_>>()
            .map(Self::Only)
    }

    /// The address of who a request is from. Each proxy adds the address that it
    /// sees to the end, what comes before those can be made up.
    pub fn visitor(&self, peer: IpAddr, forwarded: &[Option<IpAddr>]) -> IpAddr {
        let trusted = match self {
            Self::Only(trusted) => trusted,
            // Visitors have such an address too, so this only goes back one step.
            Self::Private => {
                let is_near = match peer {
                    IpAddr::V4(ip) => ip.is_loopback() || ip.is_private(),
                    IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local(),
                };
                let last = forwarded.last().copied().flatten().filter(|_| is_near);
                return last.map_or(peer, |ip| ip.to_canonical());
            }
        };
        let mut ip = peer;
        for before in forwarded.iter().rev() {
            if !trusted.iter().any(|net| net.contains(&ip)) {
                break;
            }
            let Some(before) = before else { break };
            ip = before.to_canonical();
        }
        ip
    }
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

/// Every variable that was asked for, to notice those that don't exist.
static KNOWN: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

/// Read a variable. `<name>_FILE` may point to a file instead, for secrets.
fn var(name: &str) -> Result<Option<String>> {
    let name = format!("WOBBO_{name}");
    KNOWN.lock().unwrap().insert(name.clone());
    let path = std::env::var(format!("{name}_FILE")).unwrap_or_default();
    if !path.is_empty() {
        let value = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read {name}_FILE at {path}"))?;
        let value = value.trim();
        if value.is_empty() {
            bail!("{name}_FILE at {path} is empty");
        }
        return Ok(Some(value.to_owned()));
    }
    match std::env::var(&name) {
        Ok(value) => Ok(Some(value).filter(|v| !v.is_empty())),
        Err(VarError::NotPresent) => Ok(None),
        Err(VarError::NotUnicode(_)) => bail!("{name} has characters that can't be read"),
    }
}

/// Settings that do nothing, with what may be wrong.
fn unused(set: impl Iterator<Item = String>, known: &BTreeSet<String>) -> Vec<String> {
    let mut problems = vec![];
    for name in set {
        let plain = name.strip_suffix("_FILE").unwrap_or(&name);
        if !name.starts_with("WOBBO_") || known.contains(plain) {
            continue;
        }
        let closest = known.iter().min_by_key(|other| distance(plain, other));
        problems.push(match closest {
            Some(other) if distance(plain, other) <= 3 => {
                format!("{name} is not a setting, did you mean {other}?")
            }
            _ if name.starts_with("WOBBO_OIDC_") && !known.contains("WOBBO_OIDC_CLIENT_ID") => {
                format!("{name} does nothing without WOBBO_OIDC_ISSUER")
            }
            _ => format!("{name} is not a setting, so it does nothing"),
        });
    }
    problems.sort();
    problems
}

/// How many letters to add, remove or change to get from one to the other.
fn distance(a: &str, b: &str) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.bytes().enumerate() {
        let mut before = i;
        row[0] = i + 1;
        for (j, y) in b.bytes().enumerate() {
            let changed = before + usize::from(x != y);
            before = row[j + 1];
            row[j + 1] = changed.min(before + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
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

/// A whole number. Without a maximum that people notice, as that is up to them.
fn number(name: &str, default: u32, min: u32) -> Result<u32> {
    let Some(text) = var(name)? else {
        return Ok(default);
    };
    let number = text.parse().ok().filter(|number| *number >= min);
    number.with_context(|| format!("WOBBO_{name} must be a number from {min}, not {text:?}"))
}

fn flag(name: &str, default: bool) -> Result<bool> {
    match var(name)?.as_deref() {
        None => Ok(default),
        Some("true" | "1" | "yes") => Ok(true),
        Some("false" | "0" | "no") => Ok(false),
        Some(other) => bail!("WOBBO_{name} must be true or false, not {other:?}"),
    }
}

/// A place for `name`, such as backups, in the directory of an SQLite database, or in
/// the one that the server runs in.
fn next_to(database_url: &str, name: &str) -> Option<PathBuf> {
    let Some(path) = database_url.strip_prefix("sqlite:") else {
        return Some(name.into());
    };
    let path = path.strip_prefix("//").unwrap_or(path);
    let (path, options) = path.split_once('?').unwrap_or((path, ""));
    if path == ":memory:" || path.is_empty() || options.contains("mode=memory") {
        return None;
    }
    Some(Path::new(path).parent()?.join(name))
}

impl Config {
    pub fn from_env() -> Result<Self> {
        let listen = var("LISTEN")?.unwrap_or_else(|| "127.0.0.1:8080".into());
        let oidc = match var("OIDC_ISSUER")? {
            None => None,
            Some(issuer) => Some(OidcConfig::from_env(issuer)?),
        };
        let smtp = SmtpConfig::from_env()?;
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
                None => next_to(&database_url, "backups"),
            },
            cache_dir: match var("CACHE_DIR")? {
                Some(dir) => Some(dir.into()),
                None => next_to(&database_url, "cache"),
            },
            database_url,
            public_url: var("PUBLIC_URL")?
                .unwrap_or_else(|| local_url(&listen))
                .trim_end_matches('/')
                .to_owned(),
            open_signup: flag("OPEN_SIGNUP", false)?,
            verify_email: flag("VERIFY_EMAIL", false)?,
            password_login: flag("PASSWORD_LOGIN", true)?,
            session_days,
            webhooks,
            proxies: Proxies::parse(var("TRUSTED_PROXIES")?.as_deref().unwrap_or("private"))?,
            metrics_token: var("METRICS_TOKEN")?,
            listen,
            oidc,
            smtp,
            secret_key: var("SECRET_KEY")?,
            sync_api: var("SYNC_API")?.unwrap_or_else(|| crate::sync::API.into()),
            demo: Demo::from_env()?,
            hide_sign_in: flag("HIDE_SIGN_IN", false)?,
        };
        if config.hide_sign_in && config.demo.is_none() {
            bail!("WOBBO_HIDE_SIGN_IN=true requires WOBBO_DEMO=true");
        }
        let host = (config.public_url.strip_prefix("https://"))
            .or_else(|| config.public_url.strip_prefix("http://"))
            .context("WOBBO_PUBLIC_URL must start with https:// or http://")?;
        if host.is_empty() || host.contains(['/', '?', '#', ' ']) {
            bail!(
                "WOBBO_PUBLIC_URL must be an address without a path, like https://todo.example.com"
            );
        }
        let token = config.metrics_token.as_deref().unwrap_or_default();
        if (1..16).contains(&token.len()) {
            bail!("WOBBO_METRICS_TOKEN is too easy to guess, use at least 16 characters");
        }
        if config.secret_key.as_ref().is_some_and(|key| key.len() < 16) {
            bail!("WOBBO_SECRET_KEY is too easy to guess, use at least 16 characters");
        }
        if !config.password_login && config.oidc.is_none() {
            bail!("WOBBO_PASSWORD_LOGIN=false requires single sign-on to be configured");
        }
        if config.password_login && config.oidc.as_ref().is_some_and(|o| o.auto_redirect) {
            bail!("WOBBO_OIDC_AUTO_REDIRECT=true requires WOBBO_PASSWORD_LOGIN=false");
        }
        let set = std::env::vars_os().filter_map(|(name, _)| name.into_string().ok());
        for problem in unused(set, &KNOWN.lock().unwrap()) {
            tracing::warn!("{problem}");
        }
        Ok(config)
    }

    /// Whether groups at the provider decide who is administrator.
    pub fn admin_by_group(&self) -> bool {
        (self.oidc.as_ref()).is_some_and(|oidc| !oidc.admin_groups.is_empty())
    }

    /// The public URL without a path, like browsers send it.
    pub fn origin(&self) -> &str {
        let start = self.public_url.find("://").map_or(0, |at| at + 3);
        let end = self.public_url[start..].find('/');
        end.map_or(&self.public_url, |end| &self.public_url[..start + end])
    }

    pub fn secure_cookies(&self) -> bool {
        self.public_url.starts_with("https://")
    }
}

impl Demo {
    fn from_env() -> Result<Option<Self>> {
        let demo = Self {
            hours: number("DEMO_HOURS", 24, 1)?.into(),
            email_domain: var("DEMO_EMAIL_DOMAIN")?
                .unwrap_or_else(|| "example.com".into())
                .to_lowercase(),
            per_address: number("DEMO_PER_ADDRESS", 50, 0)?,
            max_accounts: number("DEMO_MAX_ACCOUNTS", 2000, 0)?.into(),
            email: flag("DEMO_EMAIL", false)?,
        };
        let domain = &demo.email_domain;
        if domain.len() > 200
            || domain.contains(|c: char| !c.is_alphanumeric() && !"-.".contains(c))
        {
            bail!("WOBBO_DEMO_EMAIL_DOMAIN must be a name such as example.com, not {domain:?}");
        }
        Ok(flag("DEMO", false)?.then_some(demo))
    }
}

impl SmtpConfig {
    fn from_env() -> Result<Option<Self>> {
        let Some(host) = var("SMTP_HOST")? else {
            for name in ["PORT", "SECURITY", "USER", "PASSWORD", "FROM"] {
                if var(&format!("SMTP_{name}"))?.is_some() {
                    bail!("WOBBO_SMTP_{name} is set, but WOBBO_SMTP_HOST isn't");
                }
            }
            return Ok(None);
        };
        Self::new(
            host,
            var("SMTP_PORT")?.as_deref(),
            var("SMTP_SECURITY")?.as_deref(),
            var("SMTP_USER")?,
            var("SMTP_PASSWORD")?,
            var("SMTP_FROM")?.as_deref(),
        )
        .map(Some)
    }

    fn new(
        host: String,
        port: Option<&str>,
        security: Option<&str>,
        user: Option<String>,
        password: Option<String>,
        from: Option<&str>,
    ) -> Result<Self> {
        if host.contains([':', '/']) {
            bail!("WOBBO_SMTP_HOST is only a name, the port goes in WOBBO_SMTP_PORT");
        }
        let port = port
            .map(|port| port.parse::<u16>().ok().filter(|port| *port > 0))
            .map(|port| port.context("WOBBO_SMTP_PORT must be a number up to 65535"))
            .transpose()?;
        let security = match security {
            Some("tls") => Security::Tls,
            Some("starttls") => Security::Starttls,
            Some("none") => Security::None,
            Some(other) => {
                bail!("WOBBO_SMTP_SECURITY must be tls, starttls or none, not {other:?}")
            }
            None => match port {
                Some(465) => Security::Tls,
                Some(25 | 1025) => Security::None,
                _ => Security::Starttls,
            },
        };
        let port = port.unwrap_or(match security {
            Security::Tls => 465,
            Security::Starttls => 587,
            Security::None => 25,
        });
        // These would wait for each other until it takes too long.
        match (port, security) {
            (587, Security::Tls) => bail!("Port 587 needs WOBBO_SMTP_SECURITY=starttls"),
            (465, Security::Starttls | Security::None) => {
                bail!("Port 465 needs WOBBO_SMTP_SECURITY=tls")
            }
            _ => {}
        }
        let login = match (user, password) {
            (None, None) => None,
            (Some(user), Some(password)) => Some(Credentials::new(user, password)),
            (Some(_), None) => bail!("WOBBO_SMTP_USER needs WOBBO_SMTP_PASSWORD"),
            (None, Some(_)) => bail!("WOBBO_SMTP_PASSWORD needs WOBBO_SMTP_USER"),
        };
        let from = from.context("WOBBO_SMTP_FROM is required with WOBBO_SMTP_HOST")?;
        let mut from: Mailbox = from.parse().ok().with_context(|| {
            format!("WOBBO_SMTP_FROM must look like Wobbo <todo@example.com>, not {from:?}")
        })?;
        from.name.get_or_insert_with(|| "Wobbo".into());
        Ok(Self {
            host,
            port,
            security,
            login,
            from,
            timeout: Duration::from_secs(15),
        })
    }
}

/// Where to open it on this machine.
fn local_url(listen: &str) -> String {
    match listen.rsplit_once(':') {
        Some((_, "80")) | None => "http://localhost".into(),
        Some((_, port)) => format!("http://localhost:{port}"),
    }
}

/// Otherwise people only notice once they sign in.
fn checked_issuer(issuer: String) -> Result<String> {
    let has_scheme = issuer.starts_with("https://") || issuer.starts_with("http://");
    if !has_scheme || openidconnect::IssuerUrl::new(issuer.clone()).is_err() {
        bail!("WOBBO_OIDC_ISSUER must be an address that starts with https:// or http://");
    }
    Ok(issuer)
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
            issuer: checked_issuer(issuer)?,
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
    fn only_believes_proxies() {
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        let visitor = |proxies: &str, peer: &str, forwarded: &[&str]| {
            let forwarded: Vec<_> = forwarded.iter().map(|ip| ip.parse().ok()).collect();
            let proxies = Proxies::parse(proxies).unwrap();
            proxies.visitor(ip(peer), &forwarded).to_string()
        };
        // Only the last one, and not from the internet.
        let made_up = ["1.1.1.1", "192.0.2.7"];
        assert_eq!(visitor("private", "10.0.0.2", &made_up), "192.0.2.7");
        assert_eq!(visitor("private", "192.0.2.9", &made_up), "192.0.2.9");
        assert_eq!(
            visitor("private", "10.0.0.2", &["1.1.1.1", "x"]),
            "10.0.0.2"
        );
        // Someone next to the proxy is no proxy.
        let listed = "10.0.0.2, 203.0.113.0/24";
        assert_eq!(visitor(listed, "10.0.0.2", &made_up), "192.0.2.7");
        assert_eq!(visitor(listed, "10.0.0.3", &made_up), "10.0.0.3");
        // Through two of them.
        let chain = ["1.1.1.1", "192.0.2.7", "203.0.113.5"];
        assert_eq!(visitor(listed, "10.0.0.2", &chain), "192.0.2.7");
        assert_eq!(visitor(listed, "10.0.0.2", &[]), "10.0.0.2");
        assert_eq!(visitor("none", "127.0.0.1", &made_up), "127.0.0.1");
        for wrong in ["", "proxy", "10.0.0.0/40", "10.0.0.1,"] {
            assert!(Proxies::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn local_address_follows_the_port() {
        for (listen, url) in [
            ("127.0.0.1:8080", "http://localhost:8080"),
            ("[::]:9000", "http://localhost:9000"),
            ("0.0.0.0:80", "http://localhost"),
        ] {
            assert_eq!(local_url(listen), url);
        }
    }

    #[test]
    fn issuer_is_an_address() {
        assert!(checked_issuer("https://auth.example.com".into()).is_ok());
        assert!(checked_issuer("auth.example.com".into()).is_err());
        assert!(checked_issuer("https://".into()).is_err());
    }

    #[test]
    fn notices_mistakes_in_names() {
        let known = ["WOBBO_PUBLIC_URL", "WOBBO_OIDC_ISSUER"];
        let known = known.map(str::to_owned).into();
        let check = |name: &str| unused([name.to_owned()].into_iter(), &known);
        assert!(check("WOBBO_PUBLIC_URL").is_empty());
        assert!(check("WOBBO_PUBLIC_URL_FILE").is_empty());
        assert!(check("PATH").is_empty());
        assert_eq!(
            check("WOBBO_PUBLC_URL"),
            ["WOBBO_PUBLC_URL is not a setting, did you mean WOBBO_PUBLIC_URL?"]
        );
        assert_eq!(
            check("WOBBO_OIDC_CLIENT_SECRET"),
            ["WOBBO_OIDC_CLIENT_SECRET does nothing without WOBBO_OIDC_ISSUER"]
        );
        assert_eq!(
            check("WOBBO_COLOR"),
            ["WOBBO_COLOR is not a setting, so it does nothing"]
        );
    }

    #[test]
    fn mail_settings_have_to_fit_together() {
        let smtp = |port, security, user: Option<&str>, password: Option<&str>, from| {
            let own = |text: Option<&str>| text.map(str::to_owned);
            SmtpConfig::new(
                "a.example.com".into(),
                port,
                security,
                own(user),
                own(password),
                from,
            )
        };
        let from = Some("todo@example.com");
        let place = |port, security| {
            let config = smtp(port, security, None, None, from).unwrap();
            (config.port, config.security)
        };
        assert_eq!(place(None, None), (587, Security::Starttls));
        assert_eq!(place(Some("465"), None), (465, Security::Tls));
        assert_eq!(place(Some("25"), None), (25, Security::None));
        assert_eq!(place(None, Some("tls")), (465, Security::Tls));
        assert!(smtp(Some("many"), None, None, None, from).is_err());
        assert!(smtp(Some("587"), Some("tls"), None, None, from).is_err());
        assert!(smtp(Some("465"), Some("starttls"), None, None, from).is_err());
        assert!(smtp(None, Some("ssl"), None, None, from).is_err());
        assert!(smtp(None, None, Some("a"), None, from).is_err());
        assert!(smtp(None, None, None, Some("a"), from).is_err());
        assert!(smtp(None, None, None, None, None).is_err());
        assert!(smtp(None, None, None, None, Some("nobody")).is_err());
        let config = smtp(None, None, Some("me"), Some("secret"), from).unwrap();
        assert!(!format!("{config:?}").contains("secret"));
    }

    #[test]
    fn backups_go_next_to_the_database() {
        let place = |url| next_to(url, "backups").map(|path| path.to_str().unwrap().to_owned());
        assert_eq!(
            place("sqlite://data/a.db?mode=rwc").unwrap(),
            "data/backups"
        );
        assert_eq!(place("sqlite:///srv/a.db").unwrap(), "/srv/backups");
        assert_eq!(place("sqlite://a.db").unwrap(), "backups");
        assert_eq!(place("postgres://me@db/a").unwrap(), "backups");
        assert_eq!(place("sqlite::memory:"), None);
    }
}
