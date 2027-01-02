//! Demo mode: visitors open an account with examples in it, which is deleted again
//! after a while. What they can do is limited, as they can be anyone. See
//! docs/demo.md for what that is.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, Method, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App, account,
    admin::{name_of, still_admin},
    audit::{self, Area},
    auth::{
        self, Admin, ClientIp, NewUser, User, clean_email, clean_text, create_user, hash_token,
        network, start_session,
    },
    config::Demo,
    db::{Conn, DAY_MS, now},
    demo_tasks,
    error::{Error, Result},
    two_step::{READABLE, random_text},
};

const HOUR_MS: i64 = 60 * 60_000;
const CODE_MS: i64 = 10 * 60_000;
/// How long the log keeps what demo accounts did.
pub const KEEP_LOG_MS: i64 = 3 * DAY_MS;

// What one account can have. Nobody needs more to look around.
pub const MAX_PROJECTS: i64 = 20;
/// In all of their projects, also those that are completed or in the trash.
pub const MAX_TASKS: i64 = 1000;
pub const MAX_KEYS: i64 = 2;
pub const MAX_WEBHOOKS: i64 = 2;
/// People added to projects in an hour, as they don't have to agree.
const MAX_SHARES: u32 = 10;
/// Requests that change something in an hour, and how much is in those in a day.
const MAX_CHANGES: u32 = 1000;
const MAX_BYTES: u32 = 20_000_000;

/// The people that the examples are shared with.
const EXAMPLES: [&str; 2] = ["Sam", "Alex"];

const FIRST: [&str; 32] = [
    "Brave", "Breezy", "Bright", "Bubbly", "Calm", "Cheerful", "Clever", "Cosy", "Curious",
    "Daring", "Fluffy", "Friendly", "Gentle", "Golden", "Happy", "Jolly", "Kind", "Lively",
    "Lucky", "Mellow", "Merry", "Mighty", "Nimble", "Patient", "Playful", "Quick", "Quiet",
    "Sleepy", "Sunny", "Swift", "Tidy", "Witty",
];
const SECOND: [&str; 32] = [
    "Badger", "Beaver", "Bison", "Dolphin", "Falcon", "Finch", "Fox", "Gecko", "Hare", "Hedgehog",
    "Heron", "Koala", "Lemur", "Lynx", "Magpie", "Marmot", "Mole", "Moose", "Narwhal", "Otter",
    "Owl", "Panda", "Penguin", "Puffin", "Quokka", "Rabbit", "Robin", "Seal", "Sparrow",
    "Squirrel", "Turtle", "Walrus",
];

fn random_name() -> String {
    let mut bytes = [0; 2];
    getrandom::fill(&mut bytes).expect("system randomness is available");
    let pick = |names: [&'static str; 32], byte: u8| names[usize::from(byte % 32)];
    format!("{} {}", pick(FIRST, bytes[0]), pick(SECOND, bytes[1]))
}

/// Something nobody guesses, as knowing it is enough to share projects with them.
fn random_email(domain: &str) -> String {
    let name = random_name().to_lowercase().replace(' ', ".");
    format!("{name}.{}@{domain}", random_text(READABLE, 5))
}

fn too_many(message: &str) -> Error {
    Error::Client(StatusCode::TOO_MANY_REQUESTS, message.into())
}

impl User {
    pub fn is_demo(&self) -> bool {
        self.demo_until.is_some()
    }

    /// Refuse what demo accounts can't do. Most of it is in `BLOCKED`.
    pub fn require_no_demo(&self) -> Result<()> {
        match self.is_demo() {
            true => Err(Error::forbidden("This isn't available in a demo account")),
            false => Ok(()),
        }
    }

    /// A limit of the server, where zero is none, or the one for demo accounts.
    pub fn at_most(&self, max: i64, demo: i64) -> i64 {
        match (self.is_demo(), max) {
            (false, _) => max,
            (true, 0) => demo,
            (true, _) => max.min(demo),
        }
    }

    /// Whether the server never sends email for this account.
    pub fn is_without_mail(&self, app: &App) -> bool {
        self.is_demo() && !app.config.demo.as_ref().is_some_and(|demo| demo.email)
    }
}

/// What demo accounts can't change. Some would let them keep the account or get it
/// back, others send something to an address that they choose.
const BLOCKED: [&str; 5] = [
    "/me/email",
    "/me/password",
    "/me/two-step",
    "/me/sso",
    "/me/notifications/ntfy",
];

/// Check every request of a demo account that changes something, whichever way it
/// does that.
pub fn limit_changes(app: &App, user: &User, parts: &Parts) -> Result<()> {
    if !user.is_demo() || matches!(parts.method, Method::GET | Method::HEAD) {
        return Ok(());
    }
    let path = parts.uri.path();
    if BLOCKED.iter().any(|blocked| path.starts_with(blocked)) {
        user.require_no_demo()?;
    }
    let size = match parts.headers.get(header::CONTENT_LENGTH) {
        Some(size) => size.to_str().ok().and_then(|size| size.parse().ok()),
        // Some send nothing at all without saying so.
        None if parts.headers.contains_key(header::TRANSFER_ENCODING) => None,
        None => Some(0),
    };
    let size: u32 = size.ok_or_else(|| Error::bad("Say how large the request is"))?;
    let full = |_| too_many("That is a lot for a demo account. Try again later");
    let key = format!("demo changes {}", user.id);
    app.guests.check(key, MAX_CHANGES, HOUR_MS).map_err(full)?;
    let key = format!("demo bytes {}", user.id);
    app.guests.spend(key, size, MAX_BYTES, DAY_MS).map_err(full)
}

/// Whether a project can be shared with someone. Demo accounts only reach each
/// other, so that they can't bother people who use the server.
pub async fn may_share(app: &App, conn: &mut Conn, user: &User, other: &str) -> Result<bool> {
    if !user.is_demo() {
        return Ok(true);
    }
    let key = format!("demo shares {}", user.id);
    app.guests
        .check(key, MAX_SHARES, HOUR_MS)
        .map_err(|_| too_many("You added a lot of people already. Try again in an hour"))?;
    let sql = "SELECT COUNT(*) FROM users WHERE id = $1 AND demo_until IS NOT NULL";
    let count: i64 = sqlx::query_scalar(sql).bind(other).fetch_one(conn).await?;
    Ok(count > 0)
}

/// Browsers only use these. Others would be a way to send requests anywhere.
pub fn is_push_service(url: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(url) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    url.scheme() == "https"
        && url.port().is_none()
        && (host == "fcm.googleapis.com"
            || [
                ".push.services.mozilla.com",
                ".push.apple.com",
                ".notify.windows.com",
            ]
            .iter()
            .any(|end| host.ends_with(end)))
}

fn config(app: &App) -> Result<&Demo> {
    let demo = app.config.demo.as_ref();
    demo.ok_or_else(|| Error::forbidden("This server has no demo"))
}

/// What the sign-in page needs to know.
pub fn describe(app: &App) -> Value {
    match &app.config.demo {
        Some(demo) => json!({ "hours": demo.hours, "name": random_name() }),
        None => Value::Null,
    }
}

#[derive(Deserialize)]
pub struct Open {
    #[serde(default)]
    name: String,
    /// What is for today depends on it.
    timezone: Option<String>,
}

pub async fn open(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(input): Json<Open>,
) -> Result<Response> {
    let demo = config(&app)?;
    let name = match input.name.trim() {
        "" => random_name(),
        name => clean_text(name, "Name", 50)?,
    };
    let zone: Option<chrono_tz::Tz> = input.timezone.and_then(|zone| zone.parse().ok());
    let zone = zone.unwrap_or(chrono_tz::UTC);

    let mut tx = app.write().await?;
    // Whoever is first becomes administrator, which can't be a visitor.
    let (real, open): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(CASE WHEN demo_until IS NULL THEN 1 END),
             COUNT(demo_until) FROM users",
    )
    .fetch_one(&mut *tx)
    .await?;
    if real == 0 {
        return Err(Error::forbidden(
            "Create the administrator account first, the demo opens after that",
        ));
    }
    let max = demo.max_accounts + EXAMPLES.len() as i64;
    if demo.max_accounts > 0 && open >= max {
        return Err(Error::Client(
            StatusCode::SERVICE_UNAVAILABLE,
            "The demo is full right now. Try again in a while".into(),
        ));
    }
    if demo.per_address > 0 {
        let key = format!("demo {}", network(&ip));
        app.guests
            .check(key, demo.per_address, DAY_MS)
            .map_err(|_| {
                too_many("A lot of demo accounts were opened from your network. Try again tomorrow")
            })?;
    }

    let user = NewUser {
        email: random_email(&demo.email_domain),
        name,
        password_hash: None,
        oidc_subject: None,
        is_admin: false,
    };
    let id = create_user(&mut tx, user).await?;
    let until = now() + demo.hours * HOUR_MS;
    sqlx::query("UPDATE users SET demo_until = $1, settings = $2 WHERE id = $3")
        .bind(until)
        .bind(json!({ "timezone": zone.name() }).to_string())
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    let [sam, alex] = find_examples(&mut tx, &demo.email_domain, until).await?;
    demo_tasks::fill(&mut tx, &id, [&sam, &alex], zone, &app.config.public_url).await?;
    let action = "Opened a demo account";
    audit::record(&mut tx, Area::Accounts, &id, action).await?;
    let cookie = start_session(&app, &mut tx, &headers, &id).await?;
    tx.commit().await?;
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

/// Who the examples are shared with, as their IDs. Those are demo accounts as well,
/// which nobody opened. All others have the same ones, and they end along with the last.
async fn find_examples(conn: &mut Conn, domain: &str, until: i64) -> Result<[String; 2]> {
    let mut ids = EXAMPLES.map(String::from);
    for (name, id) in EXAMPLES.iter().zip(&mut ids) {
        let email = format!("{}.example@{domain}", name.to_lowercase());
        let found: Option<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE email = $1 AND demo_until IS NOT NULL")
                .bind(&email)
                .fetch_optional(&mut *conn)
                .await?;
        *id = match found {
            Some(id) => id,
            None => {
                let user = NewUser {
                    email,
                    name: (*name).into(),
                    password_hash: None,
                    oidc_subject: None,
                    is_admin: false,
                };
                create_user(conn, user).await?
            }
        };
        // Never earlier, as others may stay longer than this one when the hours changed.
        sqlx::query(
            "UPDATE users SET demo_until = $1
             WHERE id = $2 AND (demo_until IS NULL OR demo_until < $1)",
        )
        .bind(until)
        .bind(&*id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(ids)
}

// Signing in on another device.

/// Without what people put in between, and with letters that look the same.
fn hash_code(code: &str) -> String {
    let letters = code.chars().filter(char::is_ascii_alphanumeric).take(40);
    let code: String = letters
        .map(|letter| match letter.to_ascii_lowercase() {
            'o' => '0',
            'i' | 'l' => '1',
            letter => letter,
        })
        .collect();
    hash_token(&code)
}

/// Make a code, which replaces the one from before.
pub async fn create_code(State(app): State<App>, user: User) -> Result<Json<Value>> {
    if !user.is_demo() {
        return Err(Error::bad("This is only for demo accounts"));
    }
    let code = random_text(READABLE, 8);
    let expires_at = now() + CODE_MS;
    sqlx::query(
        "INSERT INTO demo_codes (user_id, code_hash, expires_at) VALUES ($1, $2, $3)
         ON CONFLICT (user_id) DO UPDATE
         SET code_hash = excluded.code_hash, expires_at = excluded.expires_at",
    )
    .bind(&user.id)
    .bind(hash_code(&code))
    .bind(expires_at)
    .execute(&app.db)
    .await?;
    let code = format!("{}-{}", &code[..4], &code[4..]).to_uppercase();
    Ok(Json(json!({ "code": code, "expires_at": expires_at })))
}

#[derive(Deserialize)]
pub struct SignIn {
    email: String,
    code: String,
}

pub async fn sign_in(
    State(app): State<App>,
    ClientIp(ip): ClientIp,
    headers: HeaderMap,
    Json(input): Json<SignIn>,
) -> Result<Response> {
    let wrong = || {
        Error::unauthorized(
            "This address or code is wrong, or the code was used already. Show a new one on your other device",
        )
    };
    let email = clean_email(&input.email).map_err(|_| wrong())?;
    let from = network(&ip);
    let keys = [
        (format!("demo {email} {from}"), app.passwords.allowed(1)),
        (format!("demo ip {from}"), app.passwords.allowed(5)),
        (format!("demo email {email}"), app.passwords.allowed(10)),
    ];
    app.passwords.attempt(&keys)?;
    let mut tx = app.write().await?;
    let id: Option<String> = sqlx::query_scalar(
        "DELETE FROM demo_codes WHERE code_hash = $1 AND expires_at > $2 AND user_id =
            (SELECT id FROM users WHERE email = $3 AND demo_until > $2 AND disabled = 0)
         RETURNING user_id",
    )
    .bind(hash_code(&input.code))
    .bind(now())
    .bind(&email)
    .fetch_optional(&mut *tx)
    .await?;
    let id = id.ok_or_else(wrong)?;
    app.passwords.succeed(&keys);
    let cookie = start_session(&app, &mut tx, &headers, &id).await?;
    let action = "Signed in with a code for the demo";
    audit::record(&mut tx, Area::SignIn, &id, action).await?;
    tx.commit().await?;
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

// The end of an account.

#[derive(Deserialize)]
pub struct Keep {
    email: String,
}

/// Turn it into a normal account. Returns the token of a link to choose a password.
pub async fn keep(
    State(app): State<App>,
    admin: Admin,
    Path(id): Path<String>,
    Json(input): Json<Keep>,
) -> Result<Json<Value>> {
    let email = clean_email(&input.email)?;
    let mut tx = app.write().await?;
    still_admin(&mut tx, &admin.0).await?;
    let name = name_of(&mut tx, &id).await?;
    let done = sqlx::query("UPDATE users SET demo_until = NULL WHERE id = $1 AND demo_until > $2")
        .bind(&id)
        .bind(now())
        .execute(&mut *tx)
        .await?;
    if done.rows_affected() == 0 {
        return Err(Error::bad("This isn't a demo account anymore"));
    }
    auth::set_email(&mut tx, &id, &email).await?;
    sqlx::query("DELETE FROM demo_codes WHERE user_id = $1")
        .bind(&id)
        .execute(&mut *tx)
        .await?;
    let token = match app.config.password_login {
        true => Some(auth::create_reset(&mut tx, &id).await?),
        false => None,
    };
    let action = format!("Made the demo account of {name} a normal one, for {email}");
    audit::record(&mut tx, Area::Accounts, &admin.0.id, &action).await?;
    tx.commit().await?;
    app.hub.notify([id]);
    Ok(Json(json!({ "token": token })))
}

impl App {
    /// The same as the server does every minute.
    pub async fn end_demos_for_tests(&self) {
        self.end_demos().await.expect("deletes them");
    }

    /// Delete the demo accounts that ended, also when the demo is off by now.
    /// Returns how many.
    pub async fn end_demos(&self) -> Result<u64> {
        let mut count = 0;
        let ended: Vec<String> =
            sqlx::query_scalar("SELECT id FROM users WHERE demo_until <= $1 ORDER BY demo_until")
                .bind(now())
                .fetch_all(&self.db)
                .await?;
        for id in ended {
            let mut tx = self.write().await?;
            // It may have become a normal one in the meantime.
            let still: i64 =
                sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE id = $1 AND demo_until <= $2")
                    .bind(&id)
                    .bind(now())
                    .fetch_one(&mut *tx)
                    .await?;
            if still == 0 {
                continue;
            }
            let mut others = account::remove(&mut tx, &id).await?;
            tx.commit().await?;
            others.push(id);
            self.hub.notify(others);
            count += 1;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_push_services_of_browsers() {
        for good in [
            "https://fcm.googleapis.com/fcm/send/abc",
            "https://updates.push.services.mozilla.com/wpush/v2/abc",
            "https://web.push.apple.com/abc",
            "https://wns2-par02p.notify.windows.com/w/?token=abc",
        ] {
            assert!(is_push_service(good), "{good}");
        }
        for bad in [
            "http://fcm.googleapis.com/fcm/send/abc",
            "https://fcm.googleapis.com:8443/abc",
            "https://fcm.googleapis.com.example.com/abc",
            "https://evilpush.apple.com/abc",
            "https://ntfy.sh/topic",
            "https://example.com/?fcm.googleapis.com",
        ] {
            assert!(!is_push_service(bad), "{bad}");
        }
    }

    #[test]
    fn codes_are_easy_to_type() {
        assert_eq!(hash_code("K7PM-2X01"), hash_code(" k7pm 2xoL "));
        assert_ne!(hash_code("K7PM-2X01"), hash_code("K7PM-2X02"));
    }
}
