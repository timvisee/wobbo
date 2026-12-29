//! Sends email through the SMTP server from the configuration, if there is one.

use std::sync::{Arc, Mutex};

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
    error::Error,
};

const MAX_SENDING: usize = 4;

type Transport = AsyncSmtpTransport<Tokio1Executor>;

#[derive(Clone)]
pub struct Mail(Option<Arc<Sender>>);

struct Sender {
    config: SmtpConfig,
    public_url: String,
    builder: AsyncSmtpTransportBuilder,
    /// Keeps connections open for a while, to use them again.
    transport: Mutex<Transport>,
    slots: Semaphore,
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
        }))))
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
        let Some(sender) = &self.0 else {
            bail!("Email isn't set up on this server");
        };
        let message = sender.message(to, subject, text, link)?;
        let _slot = sender.slots.acquire().await?;
        let transport = sender.transport.lock().unwrap().clone();
        let place = format!("{}:{}", sender.config.host, sender.config.port);
        match tokio::time::timeout(sender.config.timeout, transport.send(message)).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(error)) => {
                let text = describe(&error, &place);
                Err(anyhow::Error::new(error).context(text))
            }
            Err(_) => {
                // The connection stopped halfway, so nothing may use it again.
                *sender.transport.lock().unwrap() = sender.builder.clone().build();
                bail!("{place} didn't answer in time")
            }
        }
    }
}

impl Sender {
    fn message(&self, to: &str, subject: &str, text: &str, link: Option<&str>) -> Result<Message> {
        let to: Address = to.parse().context("This email address isn't valid")?;
        // A line break would start another header.
        let subject: String = subject
            .chars()
            .map(|letter| if letter.is_control() { ' ' } else { letter })
            .collect();
        let domain = self.config.from.email.domain();
        let plain = match link {
            Some(link) => format!("{text}\n\n{link}\n\n-- \n{}\n", self.public_url),
            None => format!("{text}\n\n-- \n{}\n", self.public_url),
        };
        Ok(Message::builder()
            .from(self.config.from.clone())
            .to(Mailbox::new(None, to))
            .subject(subject)
            .date_now()
            .message_id(Some(format!("<{}@{domain}>", uuid::Uuid::new_v4())))
            .header(AutoSubmitted)
            .multipart(MultiPart::alternative_plain_html(
                plain,
                html(text, link, &self.public_url),
            ))?)
    }
}

/// Whether trying again is of no use, such as for an address that doesn't exist.
pub fn is_final(error: &anyhow::Error) -> bool {
    let error = error.downcast_ref::<SmtpError>();
    error.is_some_and(SmtpError::is_permanent)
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

fn html(text: &str, link: Option<&str>, from: &str) -> String {
    let text = escape(text).replace('\n', "<br>\n");
    let button = link.map(escape).map_or_else(String::new, |link| {
        format!(
            "<p style=\"margin:24px 0 0\"><a href=\"{link}\" style=\"display:inline-block;padding:11px 22px;\
             border-radius:9px;background:#2f7d5b;color:#ffffff;font-weight:600;text-decoration:none\">Open</a></p>\n"
        )
    });
    let from = escape(from);
    format!(
        "<!doctype html>\n<html><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <meta name=\"color-scheme\" content=\"light dark\">\n<style>\
         :root {{ color-scheme: light dark }} \
         @media (prefers-color-scheme: dark) {{ .page {{ background: #1b1d1f !important; color: #e6e6e3 !important }} \
         .card {{ background: #25282a !important }} }}</style></head>\n\
         <body class=\"page\" style=\"margin:0;padding:28px 14px;background:#f5f5f2;color:#262a2c;\
         font:16px/1.55 system-ui,-apple-system,'Segoe UI',sans-serif\">\n\
         <div class=\"card\" style=\"max-width:480px;margin:0 auto;padding:28px;border-radius:14px;background:#ffffff\">\n\
         <p style=\"margin:0;overflow-wrap:anywhere\">{text}</p>\n{button}</div>\n\
         <p style=\"max-width:480px;margin:16px auto 0;text-align:center;font-size:13px;color:#83888b\">{from}</p>\n\
         </body></html>\n"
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
        let page = html(
            "<b>Hi</b>\n\"you\"",
            Some("http://a/\"><script>"),
            "http://a",
        );
        assert!(page.contains("&lt;b&gt;Hi&lt;/b&gt;<br>"));
        assert!(!page.contains("<script>"));
    }
}
