//! Sends events to webhooks, from a queue in the database. Each webhook gets
//! them in order, one at a time, and at least once. Follows the Standard
//! Webhooks specification, https://www.standardwebhooks.com.
//!
//! Users choose where these requests go, so they must not be a way to reach
//! what only the server can. That is checked for the address that is connected
//! to, right when that happens.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
    time::Duration,
};

use anyhow::Context;
use base64::{Engine, prelude::BASE64_STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::{
    RequestBuilder, Url,
    dns::{Name, Resolve, Resolving},
    header::CONTENT_TYPE,
    redirect::Policy,
};
use sha2::Sha256;
use tokio::{
    sync::{Notify, Semaphore, SemaphorePermit},
    task::JoinSet,
};

use crate::{
    App,
    config::Webhooks,
    db::{Flag, now},
    error::{Error, Result},
    webhooks::turn_off,
};

pub const SECRET_PREFIX: &str = "whsec_";
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long to wait after each attempt, in seconds. About a day in total.
const RETRY_AFTER: [i64; 9] = [10, 30, 120, 600, 1800, 3600, 10_800, 21_600, 43_200];
/// Turn a webhook off after refusing this many events in a row.
const MAX_REFUSED: i64 = 20;
const MAX_SENDING: usize = 32;
/// So that the webhooks of one user don't keep others waiting.
const MAX_SENDING_PER_USER: usize = 3;
const KEEP_FINISHED: usize = 50;

pub enum Outcome {
    Delivered,
    /// Something is wrong with the request, so trying again makes no sense.
    Refused(String),
    /// Worth trying again later.
    Failed(String),
    /// There is nothing at this address.
    Missing(String),
    /// The other side wants no more of these.
    Gone(String),
}

#[derive(Clone)]
pub struct Deliveries {
    wake: Arc<Notify>,
    /// For addresses anywhere, and only for public ones.
    clients: [reqwest::Client; 2],
    tests: Arc<Semaphore>,
}

impl Default for Deliveries {
    fn default() -> Self {
        let client = |local| {
            reqwest::Client::builder()
                .dns_resolver(Arc::new(Resolver { local }))
                // Would connect for us, without checking the address.
                .no_proxy()
                .redirect(Policy::none())
                .timeout(TIMEOUT)
                .pool_idle_timeout(Duration::from_secs(30))
                .user_agent("Wobbo")
                .build()
                .expect("the HTTP client has valid settings")
        };
        Self {
            wake: Default::default(),
            clients: [client(true), client(false)],
            tests: Arc::new(Semaphore::new(8)),
        }
    }
}

impl Deliveries {
    /// There may be something to send.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// For other requests to an address that a user chose, which is checked first.
    pub fn client(&self, url: &str, local: bool) -> Result<&reqwest::Client> {
        check_url(url, local)?;
        Ok(&self.clients[!local as usize])
    }

    pub async fn send_test(
        &self,
        url: &str,
        secret: &str,
        local: bool,
        id: &str,
        payload: &str,
    ) -> Result<Outcome> {
        let _permit = self.reserve_test()?;
        Ok(self.send(url, secret, local, id, payload).await)
    }

    /// Hold on to this during a test.
    pub fn reserve_test(&self) -> Result<SemaphorePermit<'_>> {
        self.tests
            .try_acquire()
            .map_err(|_| Error::bad("Others are testing too, try again in a moment"))
    }

    async fn send(&self, url: &str, secret: &str, local: bool, id: &str, payload: &str) -> Outcome {
        let timestamp = now() / 1000;
        self.post(url, local, |request| {
            request
                .header(CONTENT_TYPE, "application/json")
                .header("webhook-id", id)
                .header("webhook-timestamp", timestamp)
                .header("webhook-signature", sign(secret, id, timestamp, payload))
                .body(payload.to_owned())
        })
        .await
    }

    /// Send something to an address that a user chose.
    pub async fn post(
        &self,
        url: &str,
        local: bool,
        fill: impl FnOnce(RequestBuilder) -> RequestBuilder,
    ) -> Outcome {
        // The resolver isn't asked about addresses that are a number.
        let url = match check_url(url, local) {
            Ok(url) => url,
            Err(_) => return Outcome::Refused(NotAllowed.to_string()),
        };
        let request = fill(self.clients[!local as usize].post(url));
        // What it says is ignored, as that could reveal something.
        match request.send().await.map(|response| response.status()) {
            Ok(status) if status.is_success() => Outcome::Delivered,
            Ok(status) => {
                let text = format!("Answered with status {}", status.as_u16());
                match status.as_u16() {
                    410 => Outcome::Gone(text),
                    404 => Outcome::Missing(text),
                    300..=399 => Outcome::Refused(text + ", redirects are not followed"),
                    408 | 425 | 429 => Outcome::Failed(text),
                    400..=499 => Outcome::Refused(text),
                    _ => Outcome::Failed(text),
                }
            }
            Err(error) => Outcome::Failed(describe(&error)),
        }
    }
}

/// Explain a failed connection, without details of the network.
pub fn describe(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        return "No answer in time".into();
    }
    let mut source = std::error::Error::source(error);
    while let Some(error) = source {
        if error.is::<NotAllowed>() {
            return NotAllowed.to_string();
        }
        source = error.source();
    }
    if error.is_connect() {
        "Couldn't connect".into()
    } else {
        "The connection failed".into()
    }
}

/// The value of the signature header.
fn sign(secret: &str, id: &str, timestamp: i64, payload: &str) -> String {
    let key = secret.trim_start_matches(SECRET_PREFIX);
    let key = BASE64_STANDARD.decode(key).unwrap_or_default();
    let mut mac = Hmac::<Sha256>::new_from_slice(&key).expect("any length is fine");
    mac.update(format!("{id}.{timestamp}.{payload}").as_bytes());
    format!("v1,{}", BASE64_STANDARD.encode(mac.finalize().into_bytes()))
}

// Where requests can go.

/// Whether someone may use addresses on the network of the server.
pub fn allows_local(app: &App, is_admin: bool) -> bool {
    match app.options().webhooks {
        Webhooks::Off | Webhooks::Public => false,
        Webhooks::Admins => is_admin,
        // Visitors shouldn't get to what else is on that network.
        Webhooks::Everyone => is_admin || app.config.demo.is_none(),
    }
}

/// Check an address as far as possible without looking up its name.
pub fn check_url(url: &str, local: bool) -> Result<String> {
    let invalid = || Error::bad("The address must start with http:// or https://");
    let url = url.trim();
    if url.len() > 2000 {
        return Err(Error::bad("This address is too long"));
    }
    let parsed = Url::parse(url).map_err(|_| invalid())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(invalid());
    }
    let host = parsed.host_str().ok_or_else(invalid)?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = host.parse()
        && !is_allowed(ip, local)
    {
        return Err(Error::bad(NotAllowed.to_string()));
    }
    Ok(parsed.to_string())
}

fn is_allowed(ip: IpAddr, local: bool) -> bool {
    match ip {
        IpAddr::V4(ip) => is_allowed_v4(ip, local),
        IpAddr::V6(ip) => is_allowed_v6(ip, local),
    }
}

fn is_allowed_v4(ip: Ipv4Addr, local: bool) -> bool {
    let [a, b, c, _] = ip.octets();
    // Never of use, or for the metadata of cloud providers, which has secrets.
    let blocked = ip.is_link_local()
        || a == 0
        || a >= 224
        || matches!(ip.octets(), [100, 100, 100, 200] | [168, 63, 129, 16]);
    let internal = ip.is_private()
        || ip.is_loopback()
        || ip.is_documentation()
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19));
    !blocked && (local || !internal)
}

fn is_allowed_v6(ip: Ipv6Addr, local: bool) -> bool {
    if let Some(ip) = ip.to_ipv4_mapped() {
        return is_allowed_v4(ip, local);
    }
    let parts = ip.segments();
    // Those that lead to an IPv4 address, which is what matters then.
    let v4 = |high: u16, low: u16| Ipv4Addr::from((high as u32) << 16 | low as u32);
    if parts[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        return is_allowed_v4(v4(parts[6], parts[7]), local);
    }
    if parts[0] == 0x2002 {
        return is_allowed_v4(v4(parts[1], parts[2]), local);
    }
    let blocked = ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_unicast_link_local()
        // Metadata, like above.
        || parts == [0xfd00, 0xec2, 0, 0, 0, 0, 0, 0x254];
    let public = parts[0] & 0xe000 == 0x2000
        // Tunnels, other special uses and documentation.
        && !(parts[0] == 0x2001 && (parts[1] < 0x200 || parts[1] == 0xdb8))
        && !(parts[0] == 0x3fff && parts[1] < 0x1000);
    let internal = ip.is_loopback() || parts[0] & 0xfe00 == 0xfc00;
    !blocked && (public || (local && internal))
}

#[derive(Debug)]
struct NotAllowed;

impl fmt::Display for NotAllowed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("This address can't be used on this server")
    }
}

impl std::error::Error for NotAllowed {}

/// Looks up names, leaving out what isn't allowed. The connection is made to
/// what this returns, so there is no moment in between to change it.
struct Resolver {
    local: bool,
}

impl Resolve for Resolver {
    fn resolve(&self, name: Name) -> Resolving {
        let local = self.local;
        Box::pin(async move {
            let found = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let allowed: Vec<SocketAddr> = found.filter(|at| is_allowed(at.ip(), local)).collect();
            if allowed.is_empty() {
                return Err(Box::new(NotAllowed) as Box<dyn std::error::Error + Send + Sync>);
            }
            Ok(Box::new(allowed.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

// The queue.

/// What is next for a webhook.
#[derive(sqlx::FromRow)]
struct Next {
    id: String,
    event_id: String,
    webhook_id: String,
    url: String,
    secret: String,
    user_id: String,
    #[sqlx(try_from = "i64")]
    is_admin: Flag,
    attempts: i64,
    next_at: i64,
}

impl App {
    /// Send events until the server stops.
    pub async fn send_webhooks(self) {
        let mut sending = JoinSet::new();
        // The webhooks that are busy, with their user.
        let mut busy: HashMap<String, String> = HashMap::new();
        while !self.shutdown.is_cancelled() {
            let wait = match self.start_sending(&mut sending, &mut busy).await {
                Ok(next_at) => next_at.map_or(60_000, |at| (at - now()).clamp(0, 60_000)),
                Err(error) => {
                    tracing::warn!("failed to read the queue for webhooks: {error:?}");
                    10_000
                }
            };
            tokio::select! {
                _ = self.shutdown.cancelled() => {}
                _ = self.webhooks.wake.notified() => {}
                _ = tokio::time::sleep(Duration::from_millis(wait as u64)) => {}
                Some(done) = sending.join_next() => match done {
                    Ok(webhook_id) => { busy.remove(&webhook_id); }
                    // Sending panicked, and it isn't known for which. The
                    // others are at most sent twice.
                    Err(_) => {
                        sending.abort_all();
                        while sending.join_next().await.is_some() {}
                        busy.clear();
                        tokio::time::sleep(Duration::from_secs(10)).await;
                    }
                },
            }
        }
        // What doesn't finish is sent again after starting.
        let finish = async { while sending.join_next().await.is_some() {} };
        let _ = tokio::time::timeout(Duration::from_secs(3), finish).await;
    }

    /// Start what can be sent now. Returns when there is more to do.
    async fn start_sending(
        &self,
        sending: &mut JoinSet<String>,
        busy: &mut HashMap<String, String>,
    ) -> Result<Option<i64>> {
        let options = self.options();
        if options.webhooks == Webhooks::Off || options.maintenance {
            return Ok(None);
        }
        let queue: Vec<Next> = sqlx::query_as(
            "SELECT d.id, d.event_id, d.webhook_id, w.url, w.secret, w.user_id, u.is_admin,
                d.attempts, d.next_at
             FROM webhooks w JOIN users u ON u.id = w.user_id
             JOIN webhook_deliveries d ON d.id = (SELECT MIN(o.id) FROM webhook_deliveries o
                WHERE o.webhook_id = w.id AND o.finished_at IS NULL)
             WHERE w.enabled = 1 AND u.disabled = 0 ORDER BY d.next_at",
        )
        .fetch_all(&self.db)
        .await?;
        let mut next_at = None;
        let mut full = HashSet::new();
        for next in queue {
            if busy.contains_key(&next.webhook_id) {
                continue;
            }
            if next.next_at > now() {
                next_at = Some(next.next_at);
                break;
            }
            let of_user = busy.values().filter(|user| **user == next.user_id).count();
            if of_user >= MAX_SENDING_PER_USER {
                full.insert(next.user_id);
                continue;
            }
            if busy.len() >= MAX_SENDING {
                break;
            }
            busy.insert(next.webhook_id.clone(), next.user_id.clone());
            let app = self.clone();
            sending.spawn(async move {
                let id = next.webhook_id.clone();
                if let Err(error) = app.deliver(next).await {
                    tracing::warn!("failed to update the queue for webhooks: {error:?}");
                    // Don't keep sending the same thing in the meantime.
                    tokio::time::sleep(Duration::from_secs(10)).await;
                }
                id
            });
        }
        Ok(next_at)
    }

    async fn deliver(&self, next: Next) -> Result<()> {
        // Access may have ended after it was queued.
        let payload: Option<String> = sqlx::query_scalar(
            "SELECT d.payload FROM webhook_deliveries d JOIN webhooks w ON w.id = d.webhook_id
             WHERE d.id = $1 AND (d.project_id IS NULL OR (
                EXISTS (SELECT 1 FROM project_members m
                    WHERE m.project_id = d.project_id AND m.user_id = w.user_id)
                AND (w.all_projects = 1 OR EXISTS (SELECT 1 FROM webhook_projects p
                    WHERE p.project_id = d.project_id AND p.webhook_id = w.id))))",
        )
        .bind(&next.id)
        .fetch_optional(&self.db)
        .await?;
        let Some(payload) = payload else {
            return self
                .finish(&next, Some("Not sent, the project isn't included anymore"))
                .await;
        };
        let local = allows_local(self, next.is_admin.0);
        let outcome = self
            .webhooks
            .send(&next.url, &next.secret, local, &next.event_id, &payload)
            .await;
        let webhook_id = &next.webhook_id;
        match outcome {
            Outcome::Delivered => {
                self.finish(&next, None).await?;
                sqlx::query("UPDATE webhooks SET failures = 0 WHERE id = $1 AND failures > 0")
                    .bind(webhook_id)
                    .execute(&self.db)
                    .await?;
            }
            Outcome::Gone(error) => {
                self.finish(&next, Some(&error)).await?;
                let problem = "Turned off as the other side wants no more events (status 410).";
                turn_off(&mut *self.db.acquire().await?, webhook_id, problem).await?;
            }
            Outcome::Refused(error) | Outcome::Missing(error) => {
                self.finish(&next, Some(&error)).await?;
                let failures: Option<i64> = sqlx::query_scalar(
                    "UPDATE webhooks SET failures = failures + 1 WHERE id = $1 RETURNING failures",
                )
                .bind(webhook_id)
                .fetch_optional(&self.db)
                .await?;
                if failures.is_some_and(|failures| failures >= MAX_REFUSED) {
                    let problem = format!(
                        "Turned off after {MAX_REFUSED} events in a row were refused. {error}."
                    );
                    turn_off(&mut *self.db.acquire().await?, webhook_id, &problem).await?;
                }
            }
            Outcome::Failed(error) => {
                let Some(wait) = RETRY_AFTER.get(next.attempts as usize) else {
                    self.finish(&next, Some(&error)).await?;
                    let problem = format!("Turned off after trying for a day. {error}.");
                    return turn_off(&mut *self.db.acquire().await?, webhook_id, &problem).await;
                };
                sqlx::query(
                    "UPDATE webhook_deliveries SET attempts = attempts + 1, next_at = $1, error = $2
                     WHERE id = $3",
                )
                .bind(now() + wait * 1000)
                .bind(&error)
                .bind(&next.id)
                .execute(&self.db)
                .await
                .context("failed to plan another attempt")?;
            }
        }
        Ok(())
    }

    async fn finish(&self, next: &Next, error: Option<&str>) -> Result<()> {
        sqlx::query(
            "UPDATE webhook_deliveries SET attempts = attempts + 1, finished_at = $1, error = $2
             WHERE id = $3",
        )
        .bind(now())
        .bind(error)
        .bind(&next.id)
        .execute(&self.db)
        .await?;
        trim(self, &next.webhook_id).await
    }
}

/// Only keep the last deliveries.
pub async fn trim(app: &App, webhook_id: &str) -> Result<()> {
    let sql = format!(
        "DELETE FROM webhook_deliveries WHERE webhook_id = $1 AND finished_at IS NOT NULL
         AND id NOT IN (SELECT id FROM webhook_deliveries
            WHERE webhook_id = $1 AND finished_at IS NOT NULL
            ORDER BY finished_at DESC, id DESC LIMIT {KEEP_FINISHED})"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(webhook_id)
        .execute(&app.db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_like_the_specification() {
        // The example at standardwebhooks.com.
        let signature = sign(
            "whsec_MfKQ9r8GKYqrTwjUPD8ILPZIo2LaLaSw",
            "msg_p5jXN8AQM9LWM0D4loKWxJek",
            1_614_265_330,
            r#"{"test": 2432232314}"#,
        );
        assert_eq!(signature, "v1,g0hM9SsE+OTPJTGt/tmIKtSyZlE3uFJELVlNIOLJ1OE=");
    }

    #[test]
    fn knows_where_requests_can_go() {
        let check = |ip: &str| {
            let ip = ip.parse().unwrap();
            (is_allowed(ip, false), is_allowed(ip, true))
        };
        for ip in [
            "1.1.1.1",
            "8.8.8.8",
            "2606:4700::1111",
            "::ffff:1.1.1.1",
            "64:ff9b::101:101",
        ] {
            assert_eq!(check(ip), (true, true), "{ip}");
        }
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.5",
            "100.64.0.1",
            "198.18.0.1",
            "::1",
            "fd12::1",
            "::ffff:192.168.1.5",
            "64:ff9b::c0a8:105",
            "2002:c0a8:105::1",
        ] {
            assert_eq!(check(ip), (false, true), "{ip}");
        }
        for ip in [
            "0.0.0.0",
            "169.254.169.254",
            "100.100.100.200",
            "168.63.129.16",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "fe80::1",
            "ff02::1",
            "fd00:ec2::254",
            "::ffff:169.254.169.254",
            "2002:a9fe:a9fe::1",
            "::7f00:1",
            "2001:db8::1",
        ] {
            assert_eq!(check(ip), (false, false), "{ip}");
        }
    }

    #[test]
    fn checks_addresses() {
        for url in [
            "ftp://example.com",
            "example.com",
            "http://",
            "javascript:1",
        ] {
            assert!(check_url(url, true).is_err(), "{url}");
        }
        // Other ways to write 127.0.0.1.
        for url in [
            "http://127.1/",
            "http://2130706433/",
            "http://0x7f.0.0.1/",
            "http://[::1]/",
        ] {
            assert!(check_url(url, false).is_err(), "{url}");
            assert!(check_url(url, true).is_ok(), "{url}");
        }
        assert!(check_url("http://[::ffff:a9fe:a9fe]/", true).is_err());
    }
}
