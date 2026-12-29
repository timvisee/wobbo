//! Sending email, to a small mail server in here.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use serde_json::{Value, json};
use wobbo::config::{Security, SmtpConfig};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};

const NONE: Value = Value::Null;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Login,
    Refuses,
    Slow,
}

/// What arrived, with the commands that came before it.
type Inbox = Arc<Mutex<Vec<String>>>;

async fn mail_server(kind: Kind) -> (SmtpConfig, Inbox) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let inbox = Inbox::default();
    let received = inbox.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(talk(stream, kind, received.clone()));
        }
    });
    let config = SmtpConfig {
        host: "127.0.0.1".into(),
        port,
        security: Security::None,
        login: (kind == Kind::Login).then(|| ("robot".to_owned(), "secret word".to_owned()).into()),
        from: "Tasks <todo@example.com>".parse().unwrap(),
        timeout: Duration::from_millis(if kind == Kind::Slow { 300 } else { 10_000 }),
    };
    (config, inbox)
}

async fn talk(stream: tokio::net::TcpStream, kind: Kind, inbox: Inbox) {
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut said = String::new();
    write.write_all(b"220 test\r\n").await.unwrap();
    while let Ok(Some(line)) = lines.next_line().await {
        said += &format!("{line}\n");
        let answer = match line.split(' ').next().unwrap() {
            "EHLO" if kind == Kind::Login => "250-test\r\n250 AUTH PLAIN\r\n",
            "EHLO" => "250 test\r\n",
            "AUTH" => "235 welcome\r\n",
            "RCPT" if kind == Kind::Refuses => "550 No such person here\r\n",
            "DATA" if kind == Kind::Slow => {
                tokio::time::sleep(Duration::from_secs(5)).await;
                "354 go on\r\n"
            }
            "DATA" => {
                write.write_all(b"354 go on\r\n").await.unwrap();
                while let Ok(Some(line)) = lines.next_line().await {
                    if line == "." {
                        break;
                    }
                    said += &format!("{line}\n");
                }
                inbox.lock().unwrap().push(std::mem::take(&mut said));
                "250 thanks\r\n"
            }
            _ => "250 ok\r\n",
        };
        if write.write_all(answer.as_bytes()).await.is_err() {
            return;
        }
    }
}

/// Long lines are split in emails.
async fn arrived(inbox: &Inbox, count: usize) -> String {
    for _ in 0..200 {
        let found = inbox.lock().unwrap().clone();
        if found.len() >= count {
            return found[count - 1].replace("=\n", "").replace("=3D", "=");
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("no email arrived");
}

fn link(email: &str, kind: &str) -> String {
    let (_, rest) = email
        .split_once(&format!("http://localhost/{kind}/"))
        .unwrap();
    rest.chars().take_while(char::is_ascii_hexdigit).collect()
}

#[tokio::test]
async fn tests_say_what_is_wrong() {
    for (kind, reason) in [
        (Kind::Plain, None),
        (Kind::Login, None),
        (Kind::Refuses, Some("No such person here")),
        (Kind::Slow, Some("didn't answer in time")),
    ] {
        let (smtp, inbox) = mail_server(kind).await;
        let server = server_with(|config| config.smtp = Some(smtp)).await;
        let mut anna = server.register("anna", None).await;
        let shown = anna.ok("GET", "/admin/mail", NONE).await;
        assert_eq!(shown["host"], "127.0.0.1");
        assert!(!shown.to_string().contains("secret"));
        let (status, body) = anna.call("POST", "/admin/mail/test", NONE).await;
        let log = anna.ok("GET", "/admin/log", NONE).await["entries"][0]["action"].clone();
        match reason {
            None => {
                assert_eq!(status, 204, "{body}");
                let email = arrived(&inbox, 1).await;
                assert!(email.contains("RCPT TO:<anna@example.com>"), "{email}");
                assert!(email.contains("Auto-Submitted: auto-generated"));
                assert!(email.contains("Message-ID: <") && email.contains("Date: "));
                assert!(email.contains("text/plain") && email.contains("text/html"));
                assert_eq!(email.contains("AUTH PLAIN"), kind == Kind::Login);
                assert_eq!(log, "Sent a test email");
            }
            Some(reason) => {
                assert_eq!(status, 400);
                assert!(body["error"].as_str().unwrap().contains(reason), "{body}");
                assert_eq!(log, "Tried to send a test email, which failed");
            }
        }
    }
}

#[tokio::test]
async fn forgotten_passwords_get_a_link() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let server = server_with(|config| config.smtp = Some(smtp)).await;
    server.register("anna", None).await;
    let mut visitor = server.client();
    let info = visitor.ok("GET", "/auth", NONE).await;
    assert_eq!(info["forgot_password"], true);

    // Nobody can tell which of these exists.
    let ask = |name: &str| json!({ "email": format!("{name}@example.com") });
    let nobody = visitor.call("POST", "/auth/forgot", ask("nobody")).await;
    let anna = visitor.call("POST", "/auth/forgot", ask("anna")).await;
    assert_eq!(nobody, anna);
    let email = arrived(&inbox, 1).await;
    assert!(email.contains("RCPT TO:<anna@example.com>"));
    let body = json!({ "token": link(&email, "reset"), "password": "a new password" });
    visitor.ok("POST", "/auth/reset", body.clone()).await;
    visitor.err("POST", "/auth/reset", body, 400).await;

    for _ in 0..3 {
        visitor.ok("POST", "/auth/forgot", ask("anna")).await;
    }
    visitor.err("POST", "/auth/forgot", ask("anna"), 429).await;
    arrived(&inbox, 4).await;
    assert_eq!(inbox.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn invites_can_be_mailed() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let server = server_with(|config| config.smtp = Some(smtp)).await;
    let mut anna = server.register("anna", None).await;
    let input = json!({ "email": "ben@example.com" });
    let invite = anna.ok("POST", "/invites", input.clone()).await;
    assert!(invite["mail_error"].is_null());
    let email = arrived(&inbox, 1).await;
    assert_eq!(link(&email, "invite"), token(&invite));
    let mut ben = server.register("ben", Some(&token(&invite))).await;

    // What people choose can't become a header or markup.
    let project = ben.project("A <b>\r\nBcc: cas@example.com").await;
    let path = format!("/projects/{project}/invites");
    ben.ok("POST", &path, input).await;
    let email = arrived(&inbox, 2).await;
    assert!(
        !email.contains("\nBcc:") || !email.contains("RCPT TO:<cas"),
        "{email}"
    );
    assert!(!email.contains("<b>\n") || email.contains("&lt;b&gt;"));
    let bad = json!({ "email": "a@b\r\nRCPT TO:<cas@example.com>" });
    ben.err("POST", &path, bad, 400).await;
}

#[tokio::test]
async fn everything_works_without_email() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let shown = anna.ok("GET", "/admin/mail", NONE).await;
    assert_eq!(shown, json!({ "enabled": false }));
    let info = anna.ok("GET", "/auth", NONE).await;
    assert_eq!(info["forgot_password"], false);
    let input = json!({ "email": "ben@example.com" });
    anna.err("POST", "/auth/forgot", input.clone(), 400).await;
    anna.err("POST", "/invites", input, 400).await;
    anna.ok("POST", "/invites", NONE).await;
}

/// Skip the wait that combines emails.
async fn hurry(app: &wobbo::App) {
    sqlx::query("UPDATE notify_queue SET next_at = 0")
        .execute(&app.db)
        .await
        .unwrap();
    app.queue_reminders().await.unwrap();
}

#[tokio::test]
async fn reminders_can_be_mailed() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| {
        config.smtp = Some(smtp);
        // That is only about addresses that users choose.
        config.webhooks = wobbo::config::Webhooks::Off;
    })
    .await;
    tokio::spawn(app.clone().send_notifications());
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}/invites");
    let invite = anna
        .ok("POST", &path, json!({ "allow_signup": true }))
        .await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    let bob_id = id(&bob.state().await["user"]);

    // It's off at first.
    let shown = bob.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(
        shown["email"],
        json!({ "address": "bob@example.com", "on": false, "problem": null })
    );
    assert_eq!(shown["allowed"], false);
    for _ in 0..2 {
        bob.ok("PUT", "/me/notifications/email", NONE).await;
    }
    let shown = bob.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(shown["email"]["on"], true);
    bob.ok(
        "PATCH",
        "/me",
        json!({ "settings": { "notify_assigned": true } }),
    )
    .await;

    let task =
        json!({ "content": "Paint <b>it</b>", "project_id": project, "assignee_id": bob_id });
    let task = id(&anna.ok("POST", "/tasks", task).await);
    hurry(&app).await;
    let email = arrived(&inbox, 1).await;
    assert!(email.contains("RCPT TO:<bob@example.com>"), "{email}");
    assert!(
        email.contains("Subject: Assigned to you by anna"),
        "{email}"
    );
    assert!(email.contains(&format!("http://localhost/today?task={task}")));
    assert!(email.contains("Paint &lt;b&gt;it&lt;/b&gt;"), "{email}");

    // Coming back from the trash isn't news.
    sqlx::query("UPDATE tasks SET created_at = created_at - 120000")
        .execute(&app.db)
        .await
        .unwrap();
    anna.ok("DELETE", &format!("/tasks/{task}"), NONE).await;
    anna.ok("POST", &format!("/tasks/{task}/restore"), NONE)
        .await;
    let queued: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM notify_queue")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(queued, 0);

    // A reminder.
    let at = chrono::Utc::now() - chrono::Duration::minutes(2);
    let due = json!({
        "content": "Call the bank", "project_id": project, "assignee_id": bob_id,
        "due_date": at.format("%Y-%m-%d").to_string(), "due_time": at.format("%H:%M").to_string(),
    });
    bob.ok("POST", "/tasks", due).await;
    sqlx::query("UPDATE notify_server SET checked_at = $1")
        .bind(chrono::Utc::now().timestamp_millis() - 300_000)
        .execute(&app.db)
        .await
        .unwrap();
    hurry(&app).await;
    let email = arrived(&inbox, 2).await;
    assert!(email.contains("Subject: Call the bank"), "{email}");

    // And off again.
    bob.ok("DELETE", "/me/notifications/email", NONE).await;
    let more = json!({ "content": "More", "project_id": project, "assignee_id": bob_id });
    anna.ok("POST", "/tasks", more).await;
    hurry(&app).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert_eq!(inbox.lock().unwrap().len(), 2);
    assert_eq!(
        server_without_mail().await,
        "Email isn't set up on this server"
    );
}

async fn server_without_mail() -> String {
    let server = server_with(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    let shown = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(shown["email"], NONE);
    let (_, body) = anna.call("PUT", "/me/notifications/email", NONE).await;
    body["error"].as_str().unwrap().to_owned()
}
