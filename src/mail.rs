//! Sends email through the SMTP server from the configuration, if there is one.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result, bail};
use axum::{Json, extract::State, http::StatusCode};
use lettre::{
    Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{
        Mailbox, MultiPart,
        header::{Header, HeaderName, HeaderValue},
    },
    transport::smtp::{
        AsyncSmtpTransportBuilder, Error as SmtpError, PoolConfig, extension::ClientId,
    },
};
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use crate::{
    App,
    audit::{self, Area},
    auth::Admin,
    config::{Config, Security, SmtpConfig},
    db::now,
    error::Error,
};

const MAX_SENDING: usize = 4;

type Transport = AsyncSmtpTransport<Tokio1Executor>;

/// What an email says.
pub struct Letter<'a> {
    pub subject: &'a str,
    /// In large letters, above the text.
    pub title: Option<&'a str>,
    pub text: &'a str,
    /// What it says on it, and where it leads to.
    pub button: Option<(&'a str, &'a str)>,
    /// Where to turn off emails like this one.
    pub stop: Option<&'a str>,
}

#[derive(Clone)]
pub struct Mail(Option<Arc<Sender>>);

struct Sender {
    config: SmtpConfig,
    public_url: String,
    builder: AsyncSmtpTransportBuilder,
    /// Keeps connections open for a while, to use them again.
    transport: Mutex<Transport>,
    slots: Semaphore,
    /// Why the last email could not be sent, and when that was.
    problem: Mutex<Option<(i64, String)>>,
    failures: Mutex<Failures>,
}

/// Since the last email that was sent.
#[derive(Default)]
struct Failures {
    count: u64,
    /// Who the server refused it for. Trying again for the same address, which
    /// may just be wrong, says nothing about the others.
    refused: HashSet<String>,
}

/// Keeps others from answering automatically, such as when they are away.
#[derive(Clone)]
struct AutoSubmitted;

impl Header for AutoSubmitted {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("Auto-Submitted")
    }
    fn parse(_: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self)
    }
    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), "auto-generated".into())
    }
}

/// Lets mail programs show a button to turn these emails off (RFC 2369).
#[derive(Clone)]
struct ListUnsubscribe(String);

impl Header for ListUnsubscribe {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("List-Unsubscribe")
    }
    fn parse(text: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self(text.into()))
    }
    fn display(&self) -> HeaderValue {
        // The address must stay in one piece, however long it is.
        let text = format!("<{}>", self.0);
        HeaderValue::dangerous_new_pre_encoded(Self::name(), text.clone(), text)
    }
}

/// Says that this works without opening a page (RFC 8058).
#[derive(Clone)]
struct OneClick;

impl Header for OneClick {
    fn name() -> HeaderName {
        HeaderName::new_from_ascii_str("List-Unsubscribe-Post")
    }
    fn parse(_: &str) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        Ok(Self)
    }
    fn display(&self) -> HeaderValue {
        HeaderValue::new(Self::name(), "List-Unsubscribe=One-Click".into())
    }
}

impl Mail {
    pub fn new(config: &Config) -> Result<Self> {
        let Some(smtp) = config.smtp.clone() else {
            return Ok(Self(None));
        };
        let builder = match smtp.security {
            Security::Tls => Transport::relay(&smtp.host),
            Security::Starttls => Transport::starttls_relay(&smtp.host),
            Security::None => Ok(Transport::builder_dangerous(&smtp.host)),
        };
        let mut builder = builder
            .context("failed to prepare the connection to the mail server")?
            .port(smtp.port)
            .timeout(Some(smtp.timeout))
            .pool_config(PoolConfig::new().max_size(MAX_SENDING as u32));
        if let Some(login) = &smtp.login {
            builder = builder.credentials(login.clone());
        }
        // Some servers refuse who doesn't introduce themselves with a name.
        let url = reqwest::Url::parse(&config.public_url).ok();
        if let Some(domain) = url.as_ref().and_then(|url| url.domain()) {
            builder = builder.hello_name(ClientId::Domain(domain.to_owned()));
        }
        Ok(Self(Some(Arc::new(Sender {
            config: smtp,
            public_url: config.public_url.clone(),
            transport: Mutex::new(builder.clone().build()),
            builder,
            slots: Semaphore::new(MAX_SENDING),
            problem: Mutex::new(None),
            failures: Mutex::default(),
        }))))
    }

    /// Whether it works, for administrators. None when it isn't set up.
    pub fn health(&self) -> Option<Value> {
        let sender = self.0.as_ref()?;
        let problem = sender.problem.lock().unwrap().clone();
        Some(json!({
            "host": sender.config.host,
            "problem": problem.map(|(at, message)| json!({ "at": at, "message": message })),
        }))
    }

    /// Why, when at least this many emails in a row could not be sent.
    pub fn keeps_failing(&self, many: u64) -> Option<String> {
        let sender = self.0.as_ref()?;
        {
            let failures = sender.failures.lock().unwrap();
            if failures.count + (failures.refused.len() as u64) < many {
                return None;
            }
        }
        let problem = sender.problem.lock().unwrap();
        problem.as_ref().map(|(_, message)| message.clone())
    }

    pub fn enabled(&self) -> bool {
        self.0.is_some()
    }

    /// Send an email. The error says why it failed, for administrators.
    pub async fn send(
        &self,
        to: &str,
        subject: &str,
        text: &str,
        link: Option<&str>,
    ) -> Result<()> {
        let letter = Letter {
            subject,
            title: None,
            text,
            button: link.map(|link| ("Open", link)),
            stop: None,
        };
        self.send_letter(to, &letter).await
    }

    pub async fn send_letter(&self, to: &str, letter: &Letter<'_>) -> Result<()> {
        let Some(sender) = &self.0 else {
            bail!("Email isn't set up on this server");
        };
        let message = sender.message(to, letter)?;
        let _slot = sender.slots.acquire().await?;
        let transport = sender.transport.lock().unwrap().clone();
        let place = format!("{}:{}", sender.config.host, sender.config.port);
        let result =
            match tokio::time::timeout(sender.config.timeout, transport.send(message)).await {
                Ok(Ok(_)) => Ok(()),
                Ok(Err(error)) => {
                    let text = describe(&error, &place);
                    Err(anyhow::Error::new(error).context(text))
                }
                Err(_) => {
                    // The connection stopped halfway, so nothing may use it again.
                    *sender.transport.lock().unwrap() = sender.builder.clone().build();
                    Err(anyhow::anyhow!("{place} didn't answer in time"))
                }
            };
        match &result {
            Ok(()) => *sender.failures.lock().unwrap() = Failures::default(),
            Err(error) => {
                let mut failures = sender.failures.lock().unwrap();
                if refuses_address(error) {
                    failures.refused.insert(to.to_owned());
                } else {
                    failures.count += 1;
                }
            }
        }
        let problem = result.as_ref().err();
        *sender.problem.lock().unwrap() = problem.map(|error| (now(), error.to_string()));
        result
    }
}

impl Sender {
    fn message(&self, to: &str, letter: &Letter) -> Result<Message> {
        let to: Address = to.parse().context("This email address isn't valid")?;
        // A line break would start another header.
        let subject: String = letter
            .subject
            .chars()
            .map(|letter| if letter.is_control() { ' ' } else { letter })
            .collect();
        let domain = self.config.from.email.domain();
        let mut message = Message::builder()
            .from(self.config.from.clone())
            .to(Mailbox::new(None, to))
            .subject(subject)
            .date_now()
            .message_id(Some(format!("<{}@{domain}>", uuid::Uuid::new_v4())))
            .header(AutoSubmitted);
        if let Some(stop) = letter.stop.filter(|link| link.is_ascii()) {
            message = message.header(ListUnsubscribe(stop.to_owned()));
            // Only allowed with HTTPS.
            if stop.starts_with("https://") {
                message = message.header(OneClick);
            }
        }
        Ok(message.multipart(MultiPart::alternative_plain_html(
            plain(letter, &self.public_url),
            html(letter, &self.public_url),
        ))?)
    }
}

/// Whether trying again is of no use, such as for an address that doesn't exist.
pub fn is_final(error: &anyhow::Error) -> bool {
    let error = error.downcast_ref::<SmtpError>();
    error.is_some_and(SmtpError::is_permanent)
}

/// Whether the server answered something about an address, like 450 and 550. Not
/// that it is closed or that the password is wrong.
fn refuses_address(error: &anyhow::Error) -> bool {
    let error = error.downcast_ref::<SmtpError>();
    let code = error.and_then(SmtpError::status);
    code.is_some_and(|code| matches!(u16::from(code), 450..=452 | 550..=553))
}

fn describe(error: &SmtpError, place: &str) -> String {
    if error.is_timeout() {
        return format!("{place} didn't answer in time");
    }
    if error.status().is_some() {
        return format!("{place} refused this, {error}");
    }
    format!("Couldn't talk to {place}: {error}")
}

fn escape(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn plain(letter: &Letter, from: &str) -> String {
    let mut parts = vec![];
    parts.extend(letter.title.map(str::to_owned));
    parts.push(letter.text.to_owned());
    parts.extend(letter.button.map(|(_, link)| link.to_owned()));
    let mut text = parts.join("\n\n") + &format!("\n\n-- \n{from}\n");
    if let Some(stop) = letter.stop {
        text += &format!("Turn off these emails: {stop}\n");
    }
    text
}

/// Programs that ignore the part for dark still get a page that can be read,
/// as every color is set along with what is behind it.
const STYLE: &str = ":root { color-scheme: light dark } \
    @media (prefers-color-scheme: dark) { \
    .page { background: #1b1d1f !important; color: #e6e6e3 !important } \
    .card { background: #25282a !important; border-color: #35393b !important } \
    .line { border-color: #35393b !important } \
    .quiet, .quiet a { color: #9da3a5 !important } \
    .button { background: #7cc4a4 !important; color: #14261e !important } }";
const FONT: &str = "font:16px/1.5 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif";
const BUTTON: &str = "display:inline-block;padding:11px 22px;border:0;border-radius:9px;\
    background:#2f7d5b;color:#ffffff;font-weight:600;font-size:16px;text-decoration:none";

fn html(letter: &Letter, from: &str) -> String {
    let title = letter.title.map(escape).map_or_else(String::new, |title| {
        format!("<h1 style=\"margin:0 0 6px;font-size:20px;line-height:1.35;font-weight:650;overflow-wrap:anywhere\">{title}</h1>\n")
    });
    let lines: Vec<String> = letter.text.lines().map(escape).collect();
    // Several lines below a title are a list, such as of tasks.
    let text = if letter.title.is_some() && lines.len() > 1 {
        let row = |line: &String| {
            format!(
                "<div class=\"line\" style=\"padding:9px 0;border-top:1px solid #ebebe7;overflow-wrap:anywhere\">{line}</div>\n"
            )
        };
        let rows: String = lines.iter().map(row).collect();
        format!("<div style=\"margin-top:14px\">{rows}</div>\n")
    } else {
        let text = lines.join("<br>\n");
        format!("<p style=\"margin:0;overflow-wrap:anywhere\">{text}</p>\n")
    };
    let button = letter.button.map_or_else(String::new, |(label, link)| {
        format!(
            "<p style=\"margin:22px 0 0\"><a class=\"button\" href=\"{}\" style=\"{BUTTON}\">{}</a></p>\n",
            escape(link),
            escape(label)
        )
    });
    let mut footer = escape(from);
    if let Some(stop) = letter.stop {
        footer += &format!(
            "<br>\n<a href=\"{}\" style=\"color:#6b7174\">Turn off these emails</a>",
            escape(stop)
        );
    }
    document(&format!("{title}{text}{button}"), &footer)
}

fn document(card: &str, footer: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <meta name=\"color-scheme\" content=\"light dark\">\
         <meta name=\"supported-color-schemes\" content=\"light dark\">\n\
         <title>Wobbo</title><style>{STYLE}</style></head>\n\
         <body class=\"page\" style=\"margin:0;padding:0;background:#f5f5f2;color:#262a2c;{FONT}\">\n\
         <div class=\"page\" style=\"padding:28px 14px;background:#f5f5f2;color:#262a2c\">\n\
         <div class=\"card\" style=\"max-width:480px;margin:0 auto;padding:24px;border:1px solid #e6e6e1;\
         border-radius:14px;background:#ffffff\">\n{card}</div>\n\
         <p class=\"quiet\" style=\"max-width:480px;margin:16px auto 0;text-align:center;font-size:13px;color:#6b7174\">\
         {footer}</p>\n</div>\n</body></html>\n"
    )
}

/// A page that looks like the emails, with a button that sends a form to the
/// same address.
pub fn page(title: &str, text: &str, button: Option<&str>) -> String {
    let button = button.map(escape).map_or_else(String::new, |label| {
        format!(
            "<form method=\"post\" style=\"margin:22px 0 0\">\
             <button class=\"button\" style=\"{BUTTON};cursor:pointer\">{label}</button></form>\n"
        )
    });
    let (title, text) = (escape(title), escape(text));
    document(
        &format!(
            "<h1 style=\"margin:0 0 6px;font-size:20px;line-height:1.35\">{title}</h1>\n\
             <p style=\"margin:0;overflow-wrap:anywhere\">{text}</p>\n{button}"
        ),
        "",
    )
}

/// How it is set up, for administrators. Without the password.
pub async fn show(State(app): State<App>, _admin: Admin) -> Json<Value> {
    Json(match &app.config.smtp {
        None => json!({ "enabled": false }),
        Some(smtp) => json!({
            "enabled": true,
            "host": smtp.host,
            "port": smtp.port,
            "security": smtp.security,
            "from": smtp.from.to_string(),
        }),
    })
}

/// Send a test to the administrator who asks for it.
pub async fn test(State(app): State<App>, admin: Admin) -> Result<StatusCode, Error> {
    let name = app.options().name.clone();
    let text = format!("This is a test from {name}. If you can read this, email works.");
    let result = app
        .mail
        .send(&admin.0.email, &format!("Test from {name}"), &text, None)
        .await;
    let action = match &result {
        Ok(()) => "Sent a test email",
        Err(_) => "Tried to send a test email, which failed",
    };
    let mut conn = app.db.acquire().await?;
    audit::record(&mut conn, Area::Server, &admin.0.id, action).await?;
    result.map_err(|error| Error::bad(error.to_string()))?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_has_no_markup_of_others() {
        let letter = Letter {
            subject: "",
            title: None,
            text: "<b>Hi</b>\n\"you\"",
            button: Some(("Open", "http://a/\"><script>")),
            stop: None,
        };
        let page = html(&letter, "http://a");
        assert!(page.contains("&lt;b&gt;Hi&lt;/b&gt;<br>"));
        assert!(!page.contains("<script>"));
    }
}
