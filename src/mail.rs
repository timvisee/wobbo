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
        Attachment, Mailbox, MultiPart, SinglePart,
        header::{ContentType, Header, HeaderName, HeaderValue},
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
    auth::{Admin, Settings},
    config::{Config, Security, SmtpConfig},
    db::now,
    error::Error,
};

const MAX_SENDING: usize = 4;

/// Goes along with every email, as many programs don't load pictures from elsewhere
/// and none show an SVG.
const ICON: &[u8] = include_bytes!("mail-icon.png");
/// Dots in the colors of priorities, as in `web/src/app.css`. Pictures, as the dark mode of
/// some programs, such as Thunderbird, takes away the colors of text.
const DOTS: [&[u8]; 3] = [
    include_bytes!("mail-priority-1.png"),
    include_bytes!("mail-priority-2.png"),
    include_bytes!("mail-priority-3.png"),
];

type Transport = AsyncSmtpTransport<Tokio1Executor>;

/// What an email says.
#[derive(Default)]
pub struct Letter<'a> {
    pub subject: &'a str,
    /// In small letters above the title, such as who did it.
    pub above: Option<&'a str>,
    /// In large letters, above the text.
    pub title: Option<&'a str>,
    pub text: &'a str,
    /// Below the text, such as tasks.
    pub list: Vec<Item>,
    /// Such as the project of a task, in a table.
    pub details: Vec<(&'static str, String)>,
    /// What it says on it, and where it leads to.
    pub button: Option<(&'a str, &'a str)>,
    /// The same for something else to do, which stands out less.
    pub other: Option<(&'a str, &'a str)>,
    /// Where to turn off emails like this one.
    pub stop: Option<&'a str>,
    pub accent: Accent,
}

/// The color of the button, with that of the text on it. Every color is written
/// as `#rrggbb`, as it ends up in the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Accent {
    light: (String, &'static str),
    dark: (String, &'static str),
}

impl Default for Accent {
    fn default() -> Self {
        Self::named("green")
    }
}

impl Accent {
    /// One of those to choose from, as in `web/src/app.css`.
    pub fn named(name: &str) -> Self {
        let (light, dark) = match name {
            "blue" => ("#2766b8", "#7fb2f0"),
            "violet" => ("#6d4bb5", "#b39bea"),
            "rose" => ("#b03468", "#ef93b7"),
            "amber" => ("#8f5a00", "#e0b04f"),
            "slate" => ("#4a5866", "#aebccb"),
            "apricot" => ("#ffa566", "#ffb27d"),
            _ => ("#4c6b35", "#a9c98a"),
        };
        let with_text = |color: &str| (color.to_owned(), text_on(color));
        Self {
            light: with_text(light),
            dark: with_text(dark),
        }
    }

    /// The one that someone chose, or else what is usual on this server.
    pub fn of(settings: &Settings, usual: &str) -> Self {
        let mut accent = Self::named(settings.text("accent").unwrap_or(usual));
        let own = |mode: &str| {
            let color = settings.get("look")?.get(mode)?.get("accent")?.as_str()?;
            let digits = color.strip_prefix('#')?;
            let valid = digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit());
            valid.then(|| (color.to_owned(), text_on(color)))
        };
        accent.light = own("light").unwrap_or(accent.light);
        accent.dark = own("dark").unwrap_or(accent.dark);
        accent
    }

    fn style(&self) -> String {
        let (color, _) = &self.light;
        format!("background:{color};border-color:{color}")
    }

    fn dark_style(&self) -> String {
        let (color, text) = &self.dark;
        format!(
            " @media (prefers-color-scheme: dark) {{ .button {{ background: {color} !important; \
             border-color: {color} !important; color: {text} !important }} \
             .label {{ color: {text} !important }} }}"
        )
    }
}

/// Dark or white, whichever is easier to read on a color.
fn text_on(color: &str) -> &'static str {
    let part = |at: usize| {
        let value = u8::from_str_radix(&color[at..at + 2], 16).unwrap_or_default();
        (f64::from(value) / 255.0).powf(2.2)
    };
    let light = 0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5);
    if light > 0.18 { "#101614" } else { "#ffffff" }
}

/// One of a list.
pub struct Item {
    pub name: String,
    /// In small letters, below the name.
    pub about: String,
    /// From 1, which is urgent, to 4 for none.
    pub priority: i64,
    pub link: Option<String>,
}

/// As in `web/src/lib/priorities.ts`.
pub fn priority_name(priority: i64) -> Option<&'static str> {
    match priority {
        1 => Some("Urgent"),
        2 => Some("High"),
        3 => Some("Medium"),
        _ => None,
    }
}

/// A dot in the color of a priority, of which the picture comes with the email.
fn dot(priority: i64) -> Option<String> {
    let name = priority_name(priority)?;
    Some(format!(
        "<img src=\"cid:priority-{priority}\" width=\"9\" height=\"9\" alt=\"{name}\" title=\"Priority: {name}\" \
         style=\"border:0;width:9px;height:9px;font-size:9px;vertical-align:2px\">"
    ))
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
            "from": sender.config.from.email.to_string(),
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
        button: Option<(&str, &str)>,
        accent: Accent,
    ) -> Result<()> {
        let letter = Letter {
            subject,
            title: Some(subject),
            text,
            button,
            accent,
            ..Letter::default()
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
        let picture = |name: &str, data: &[u8]| -> anyhow::Result<SinglePart> {
            let picture = Attachment::new_inline(name.to_owned());
            Ok(picture.body(data.to_vec(), ContentType::parse("image/png")?))
        };
        let html = html(letter, &self.public_url);
        let mut page = MultiPart::related()
            .singlepart(SinglePart::html(html.clone()))
            .singlepart(picture("icon", ICON)?);
        for (index, dot) in DOTS.iter().enumerate() {
            let name = format!("priority-{}", index + 1);
            if html.contains(&format!("\"cid:{name}\"")) {
                page = page.singlepart(picture(&name, dot)?);
            }
        }
        let text = SinglePart::plain(plain(letter, &self.public_url));
        Ok(message.multipart(MultiPart::alternative().singlepart(text).multipart(page))?)
    }
}

/// Whether trying again is of no use, such as for an address that doesn't exist.
/// A wrong password is not: an administrator can correct that meanwhile.
pub fn is_final(error: &anyhow::Error) -> bool {
    let smtp = error.downcast_ref::<SmtpError>();
    let code = smtp.and_then(SmtpError::status).map(u16::from);
    smtp.is_some_and(SmtpError::is_permanent)
        && !code.is_some_and(|code| matches!(code, 530 | 534 | 535 | 538))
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

/// Text of people, with places to break long words such as links. Not every
/// program does that by itself, and then the whole email gets wider.
fn words(text: &str) -> String {
    let mut parts = vec![String::new()];
    let mut length = 0;
    for char in text.chars() {
        length = if char.is_whitespace() { 0 } else { length + 1 };
        if length > 24 {
            parts.push(String::new());
            length = 1;
        }
        parts.last_mut().unwrap().push(char);
    }
    let parts: Vec<_> = parts.iter().map(|part| escape(part)).collect();
    parts.join("<wbr>")
}

/// The same for programs that only show text.
fn plain(letter: &Letter, from: &str) -> String {
    let mut parts = vec![];
    parts.extend(letter.above.map(str::to_owned));
    if let Some(title) = letter.title {
        let width = title.chars().count().min(60);
        parts.push(format!("{title}\n{}", "=".repeat(width)));
    }
    if !letter.text.is_empty() {
        parts.push(letter.text.to_owned());
    }
    // With a link they take several lines.
    let gap = match letter.list.iter().any(|item| item.link.is_some()) {
        true => "\n\n",
        false => "\n",
    };
    let item = |item: &Item| {
        let priority = priority_name(item.priority).map(|name| match name {
            "Urgent" => name.to_owned(),
            name => format!("{name} priority"),
        });
        let about = Some(item.about.clone()).filter(|about| !about.is_empty());
        let about: Vec<_> = about.into_iter().chain(priority).collect();
        let mut lines = vec![item.name.clone()];
        lines.extend(Some(about.join(" · ")).filter(|about| !about.is_empty()));
        lines.extend(item.link.clone());
        format!("- {}", lines.join("\n  "))
    };
    if !letter.list.is_empty() {
        parts.push(letter.list.iter().map(item).collect::<Vec<_>>().join(gap));
    }
    if !letter.details.is_empty() {
        let longest = letter.details.iter().map(|(name, _)| name.len()).max();
        let width = longest.unwrap_or_default() + 3;
        let row = |(name, value): &(&str, String)| {
            // Below each other, also with several lines.
            let value = value
                .lines()
                .collect::<Vec<_>>()
                .join(&format!("\n{:width$}", ""));
            format!("{:<width$}{value}", format!("{name}:"))
        };
        parts.push(
            letter
                .details
                .iter()
                .map(row)
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    parts.extend(
        letter
            .button
            .map(|(label, link)| format!("{label}:\n{link}")),
    );
    parts.extend(
        letter
            .other
            .map(|(label, link)| format!("{label}:\n{link}")),
    );
    parts.push(match letter.stop {
        Some(stop) => format!(
            "-- \nYou get this because you turned on notifications by email.\n\n\
             Notification settings:\n{from}{SETTINGS}\n\nTurn off these emails:\n{stop}\n"
        ),
        None => format!("-- \nSent by {from}\n"),
    });
    parts.join("\n\n")
}

/// Programs that ignore the part for dark still get a page that can be read,
/// as every color is set along with what is behind it.
const STYLE: &str = ":root { color-scheme: light dark } \
    @media (prefers-color-scheme: dark) { \
    .page { background: #1b1d1f !important; color: #e6e6e3 !important } .text { color: #e6e6e3 !important } \
    .card { background: #25282a !important; border-color: #35393b !important } \
    .line { border-color: #35393b !important } \
    .quiet, .quiet a { color: #9da3a5 !important } \
    .name { color: #e6e6e3 !important } }";
const SETTINGS: &str = "/settings#reminders";
/// Outlook on Windows takes Times for every font that it doesn't know.
const OUTLOOK: &str = "<!--[if mso]><style>table, td, h1, p, a, span \
    { font-family: 'Segoe UI', Arial, sans-serif !important }</style><![endif]-->";
const FONT: &str = "font:16px/1.5 -apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";
const TITLE: &str = "margin:0 0 6px;font-size:22px;line-height:1.35;font-weight:600;overflow-wrap:anywhere;word-break:break-word";
const CELL: &str = "padding:9px 0;border-top:1px solid #ebebe7;border-top-color:rgba(128,132,128,.2);font-size:15px;line-height:1.5;vertical-align:top;overflow-wrap:anywhere;word-break:break-word";
const BUTTON: &str = "display:block;text-align:center;padding:9px 20px;border:2px solid;border-radius:9px;\
    font-weight:600;font-size:16px;text-decoration:none";

fn html(letter: &Letter, from: &str) -> String {
    let title = letter.title.map(words).map_or_else(String::new, |title| {
        format!("<h1 style=\"{TITLE}\">{title}</h1>\n")
    });
    let above = letter.above.map(words).map_or_else(String::new, |above| {
        format!(
            "<p class=\"quiet\" style=\"margin:0 0 2px;font-size:14px;color:#6b7174\">{above}</p>\n"
        )
    });
    // In a column of their own, to keep the names below each other.
    let dots = letter.list.iter().any(|item| dot(item.priority).is_some());
    let item = |item: &Item| {
        let mut name = words(&item.name);
        if let Some(link) = item.link.as_deref().map(escape) {
            name = format!(
                "<a class=\"name\" href=\"{link}\" style=\"color:#262a2c;text-decoration:none\">{name}</a>"
            );
        }
        let dot = match dots {
            true => format!(
                "<td class=\"line\" width=\"12\" style=\"{CELL};width:12px;padding-right:8px\">{}</td>",
                dot(item.priority).unwrap_or_default()
            ),
            false => String::new(),
        };
        if !item.about.is_empty() {
            name += &format!(
                "<br><span class=\"quiet\" style=\"font-size:13px;color:#6b7174\">{}</span>",
                words(&item.about)
            );
        }
        format!("<tr>{dot}<td class=\"line\" style=\"{CELL}\">{name}</td></tr>\n")
    };
    let list = match letter.list.is_empty() {
        true => String::new(),
        false => table(&letter.list.iter().map(item).collect::<String>()),
    };
    let lines: Vec<String> = letter.text.lines().map(words).collect();
    let text = if lines.is_empty() {
        String::new()
    } else {
        let text = lines.join("<br>\n");
        format!("<p style=\"margin:0;overflow-wrap:anywhere;word-break:break-word\">{text}</p>\n")
    };
    let row = |(name, value): &(&str, String)| {
        let mut value = words(value).replace('\n', "<br>\n");
        let priority = (1..=3).find(|n| *name == "Priority" && priority_name(*n) == Some(&*value));
        if let Some(dot) = priority.and_then(dot) {
            value = format!("{dot} &nbsp;{value}");
        }
        format!(
            "<tr><td class=\"line quiet\" width=\"82\" style=\"{CELL};width:82px;padding-right:14px;color:#6b7174\">{name}</td>\
             <td class=\"line\" style=\"{CELL}\">{value}</td></tr>\n"
        )
    };
    let details = match letter.details.is_empty() {
        true => String::new(),
        false => table(&letter.details.iter().map(row).collect::<String>()),
    };
    // The color of the text is apart from that of the button, as the dark mode of
    // Thunderbird takes away the background when it has both and they are close.
    let button = letter.button.map_or_else(String::new, |(label, link)| {
        format!(
            "<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"width:100%\">\
             <tr>{}</tr><tr><td class=\"button\" align=\"center\" bgcolor=\"{}\" \
             style=\"border-radius:9px;mso-padding-alt:11px 22px;{style}\">\
             <a class=\"button\" href=\"{}\" style=\"{BUTTON};{style}\"><span class=\"label\" style=\"color:{}\">{}</span></a></td></tr></table>\n",
            space(22),
            letter.accent.light.0,
            escape(link),
            letter.accent.light.1,
            escape(label),
            style = letter.accent.style(),
        )
    });
    let other = letter.other.map_or_else(String::new, |(label, link)| {
        format!(
            "<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"width:100%\">\
             <tr>{}</tr><tr><td align=\"center\" style=\"mso-padding-alt:11px 22px\">\
             <a class=\"name line\" href=\"{}\" style=\"{BUTTON};border-color:#dcdcd7;border-color:rgba(128,132,128,.35);color:#262a2c\">{}</a></td></tr></table>\n",
            space(10),
            escape(link),
            escape(label),
        )
    });
    let from = escape(from);
    let link =
        |link: &str, text: &str| format!("<a href=\"{link}\" style=\"color:#6b7174\">{text}</a>");
    let footer = match letter.stop {
        Some(stop) => format!(
            "You get this because you turned on notifications by email.<br>\n{} &nbsp;·&nbsp; {}",
            link(&format!("{from}{SETTINGS}"), "Notification settings"),
            link(&escape(stop), "Turn off these emails")
        ),
        None => format!("Sent by {}", link(&from, &from)),
    };
    document(
        "cid:icon",
        &letter.accent,
        &format!("{above}{title}{text}{list}{details}{button}{other}"),
        &footer,
    )
}

fn table(rows: &str) -> String {
    format!(
        "<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" \
         style=\"width:100%;border-collapse:collapse\">\n<tr>{}</tr>\n{rows}</table>\n",
        space(8)
    )
}

/// A cell that only takes height, as not every program knows margins of tables.
fn space(height: u8) -> String {
    format!(
        "<td height=\"{height}\" style=\"height:{height}px;font-size:0;line-height:0\">&nbsp;</td>"
    )
}

/// Laid out with tables, as some programs for email know little else.
fn document(icon: &str, accent: &Accent, card: &str, footer: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <meta name=\"color-scheme\" content=\"light dark\">\
         <meta name=\"supported-color-schemes\" content=\"light dark\">\n\
         <meta name=\"format-detection\" content=\"telephone=no,date=no,address=no,email=no\">\n\
         <title>Wobbo</title><style>{STYLE}{}</style>{OUTLOOK}</head>\n\
         <body class=\"page\" style=\"margin:0;padding:0;background:#f5f5f2;color:#262a2c;{FONT}\">\n\
         <table class=\"page\" role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" \
         bgcolor=\"#f5f5f2\" style=\"width:100%;background:#f5f5f2\"><tr>\
         <td align=\"center\" style=\"padding:28px 14px\">\n\
         <table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" align=\"center\"><tr>\
         <td width=\"32\"><img src=\"{icon}\" width=\"32\" height=\"32\" alt=\"\" style=\"display:block;border:0;width:32px;height:32px\"></td>\
         <td class=\"text\" style=\"padding-left:10px;{FONT};font-size:17px;font-weight:600;color:#262a2c\">Wobbo</td></tr>\
         <tr>{}</tr></table>\n\
         <!--[if mso]><table role=\"presentation\" width=\"480\" align=\"center\" cellpadding=\"0\" cellspacing=\"0\"><tr><td><![endif]-->\n\
         <table class=\"card\" role=\"presentation\" width=\"100%\" align=\"center\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" bgcolor=\"#ffffff\" \
         style=\"width:100%;max-width:480px;border:1px solid #e6e6e1;border-color:rgba(128,132,128,.24);border-collapse:separate;border-radius:14px;background:#ffffff\"><tr>\
         <td class=\"text\" align=\"left\" style=\"padding:26px;{FONT};color:#262a2c;text-align:left\">\n{card}</td></tr></table>\n\
         <!--[if mso]></td></tr></table><![endif]-->\n\
         <table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"width:100%\"><tr>\
         <td class=\"quiet\" align=\"center\" style=\"padding-top:18px;{FONT};font-size:13px;line-height:1.6;color:#6b7174;text-align:center\">\
         {footer}</td></tr></table>\n</td></tr></table>\n</body></html>\n",
        accent.dark_style(),
        space(16)
    )
}

/// A page that looks like the emails, with a button that sends a form to the
/// same address.
pub fn page(accent: &Accent, title: &str, text: &str, button: Option<&str>) -> String {
    let button = button.map(escape).map_or_else(String::new, |label| {
        format!(
            "<form method=\"post\" style=\"margin:22px 0 0\">\
             <button class=\"button\" style=\"{BUTTON};{};color:{};width:100%;cursor:pointer\">{label}</button></form>\n",
            accent.style(),
            accent.light.1,
        )
    });
    let (title, text) = (escape(title), escape(text));
    document(
        "/icon-192.png",
        accent,
        &format!(
            "<h1 style=\"{TITLE}\">{title}</h1>\n\
             <p style=\"margin:0;overflow-wrap:anywhere;word-break:break-word\">{text}</p>\n{button}"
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
    let accent = Accent::of(&admin.0.settings, &app.options().accent);
    let result = app
        .mail
        .send(
            &admin.0.email,
            &format!("Test from {name}"),
            &text,
            None,
            accent,
        )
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
            text: "<b>Hi</b>\n\"you\"",
            details: vec![("Notes", "<i>1</i>\n2".into())],
            button: Some(("Open", "http://a/\"><script>")),
            ..Letter::default()
        };
        let page = html(&letter, "http://a");
        assert!(page.contains("&lt;b&gt;Hi&lt;/b&gt;<br>"));
        assert!(page.contains("&lt;i&gt;1&lt;/i&gt;<br>"));
        assert!(!page.contains("<script>"));
        let long = "https://example.com/a&b/something";
        assert_eq!(words(long), "https://example.com/a&amp;b/<wbr>something");
        assert_eq!(
            words("a few normal words, and more"),
            "a few normal words, and more"
        );
    }

    #[test]
    fn has_the_colors_of_who_gets_it() {
        let of = |text: &str| Accent::of(&Settings::from(text.to_owned()), "blue");
        assert_eq!(of("{}"), Accent::named("blue"));
        assert_eq!(of("{}").light.1, "#ffffff");
        assert_eq!(of(r#"{"accent":"rose"}"#), Accent::named("rose"));
        let look = r##"{"light":{"accent":"#ffee00"},"dark":{"accent":"red;}"}}"##;
        let own = of(&format!(r#"{{"accent":"rose","look":{look}}}"#));
        assert_eq!(own.light, ("#ffee00".to_owned(), "#101614"));
        assert_eq!(own.dark, Accent::named("rose").dark);
    }

    #[test]
    fn plain_text_is_laid_out() {
        let letter = Letter {
            title: Some("Water the plants"),
            above: Some("From Anna"),
            list: vec![Item {
                name: "Buy a can".into(),
                about: "18:00 · Home".into(),
                priority: 2,
                link: Some("http://a/today?task=2".into()),
            }],
            details: vec![
                ("Date", "Today at 18:00".into()),
                ("Notes", "Living room\nBalcony".into()),
            ],
            button: Some(("Open task", "http://a/today?task=1")),
            ..Letter::default()
        };
        let expected = "From Anna\n\nWater the plants\n================\n\n\
            - Buy a can\n  18:00 · Home · High priority\n  http://a/today?task=2\n\n\
            Date:   Today at 18:00\nNotes:  Living room\n        Balcony\n\n\
            Open task:\nhttp://a/today?task=1\n\n-- \nSent by http://a\n";
        assert_eq!(plain(&letter, "http://a"), expected);
    }
}
