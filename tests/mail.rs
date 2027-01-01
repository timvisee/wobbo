//! Sending email, to a small mail server in here.

mod common;

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use common::*;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpListener,
};
use wobbo::config::{Security, SmtpConfig};

const NONE: Value = Value::Null;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Plain,
    Login,
    Refuses,
    /// Its password changed.
    Locked,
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
        login: matches!(kind, Kind::Login | Kind::Locked)
            .then(|| ("robot".to_owned(), "secret word".to_owned()).into()),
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
            "EHLO" if matches!(kind, Kind::Login | Kind::Locked) => {
                "250-test\r\n250 AUTH PLAIN\r\n"
            }
            "EHLO" => "250 test\r\n",
            "AUTH" if kind == Kind::Locked => "535 Wrong password\r\n",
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

/// An administrator can correct the password meanwhile. An address stays wrong.
#[tokio::test]
async fn emails_wait_while_the_password_is_wrong() {
    for (kind, left) in [(Kind::Locked, 1), (Kind::Refuses, 0)] {
        let (smtp, _) = mail_server(kind).await;
        let app = app_with(|config| config.smtp = Some(smtp)).await;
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
        bob.ok("PUT", "/me/notifications/email", NONE).await;
        let settings = json!({ "settings": { "notify_assigned": true } });
        bob.ok("PATCH", "/me", settings).await;
        let task = json!({ "content": "Paint", "project_id": project, "assignee_id": bob_id });
        anna.task(task).await;
        let count = async |sql: &'static str| -> i64 {
            sqlx::query_scalar(sql).fetch_one(&app.db).await.unwrap()
        };
        assert_eq!(count("SELECT COUNT(*) FROM notify_queue").await, 1);
        hurry(&app).await;
        // It's sent in the background.
        for _ in 0..100 {
            let tried = "SELECT COUNT(*) FROM notify_queue WHERE next_at = 0";
            if count(tried).await == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(count("SELECT COUNT(*) FROM notify_queue").await, left);
    }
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
    // As text, and as a page with the icon along with it.
    assert!(email.contains("Project:  Home"), "{email}");
    assert!(email.contains("Content-ID: <icon>") && email.contains("cid:icon"));
    assert!(email.contains("http://localhost/settings#reminders"));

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

#[tokio::test]
async fn administrators_hear_about_failing_backups() {
    let dir = std::env::temp_dir().join(format!("wobbo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    // A file, so that nothing can be saved in there.
    let backups = dir.join("backups");
    std::fs::write(&backups, "").unwrap();
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| {
        config.smtp = Some(smtp);
        config.backup_dir = Some(backups.clone());
        if config.database_url.starts_with("sqlite:") {
            config.database_url = format!("sqlite://{}/a.db?mode=rwc", dir.display());
        }
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", NONE).await);
    let mut ben = server.register("ben", Some(&invite)).await;

    app.run_due_jobs().await.unwrap();
    app.check_problems().await.unwrap();
    let email = arrived(&inbox, 1).await;
    assert!(email.contains("RCPT TO:<anna@example.com>"), "{email}");
    assert!(email.contains("Subject: Wobbo: The last backup failed"));
    assert!(email.contains("http://localhost/admin"));
    let problems = anna.state().await["server"]["problems"].clone();
    assert_eq!(problems[0]["name"], "backup");
    assert!(ben.state().await["server"].get("problems").is_none());

    // Once is enough.
    app.check_problems().await.unwrap();
    assert_eq!(inbox.lock().unwrap().len(), 1);
    // Also in the panel, but only for administrators.
    let notices = anna.ok("GET", "/notices", NONE).await;
    assert_eq!(notices["items"].as_array().unwrap().len(), 1);
    assert_eq!(notices["items"][0]["kind"], "problem");
    let body = notices["items"][0]["body"].as_str().unwrap();
    assert!(body.starts_with("The last backup failed\n"), "{body}");
    let notices = ben.ok("GET", "/notices", NONE).await;
    assert_eq!(notices["items"], json!([]));

    // It isn't tried again right away, but an hour later it is.
    std::fs::remove_file(&backups).unwrap();
    app.run_due_jobs().await.unwrap();
    app.check_problems().await.unwrap();
    assert_eq!(inbox.lock().unwrap().len(), 1);
    sqlx::query("UPDATE jobs SET started_at = started_at - 3700000 WHERE name = 'backup'")
        .execute(&app.db)
        .await
        .unwrap();
    // To someone else from now on.
    let input = json!({ "problem_address": "not an address" });
    anna.err("PATCH", "/admin/options", input, 400).await;
    let input = json!({ "problem_address": "ops@example.com" });
    anna.ok("PATCH", "/admin/options", input).await;
    app.run_due_jobs().await.unwrap();
    app.check_problems().await.unwrap();
    let email = arrived(&inbox, 2).await;
    assert!(email.contains("RCPT TO:<ops@example.com>"), "{email}");
    assert!(email.contains("Solved: The last backup failed"));
    assert_eq!(anna.state().await["server"]["problems"], json!([]));
    let notices = anna.ok("GET", "/notices", Value::Null).await;
    assert_eq!(notices["items"], json!([]));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Nobody would notice otherwise, so there is no setting for this one.
#[tokio::test]
async fn always_tells_that_syncing_stopped() {
    let router = axum::Router::new().route(
        "/sync",
        axum::routing::post(async |headers: axum::http::HeaderMap| {
            let status = match headers["authorization"] == "Bearer good" {
                true => 200,
                false => 401,
            };
            let user = json!({ "id": "me", "email": "me@example.com" });
            let projects = json!([{ "id": "p", "name": "Garden" }]);
            let answer = json!({ "sync_token": "1", "user": user, "projects": projects });
            (
                axum::http::StatusCode::from_u16(status).unwrap(),
                axum::Json(answer),
            )
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| {
        config.smtp = Some(smtp);
        config.sync_api = url;
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let input =
        json!({ "token": "good", "projects": ["p"], "new_projects": false, "deletes": true });
    anna.ok("PUT", "/me/sync", input).await;
    app.sync_now().await.unwrap();
    assert!(inbox.lock().unwrap().is_empty());
    sqlx::query("UPDATE account_syncs SET token = 'unreadable', next_at = 0")
        .execute(&app.db)
        .await
        .unwrap();
    app.sync_now().await.unwrap();
    let email = arrived(&inbox, 1).await;
    assert!(email.contains("RCPT TO:<anna@example.com>"), "{email}");
    assert!(email.contains("Syncing stopped working"), "{email}");
    assert!(email.contains("http://localhost/settings/data"), "{email}");
    assert!(email.contains("Last synced:  Today at "), "{email}");
    assert!(email.contains("New changes are not synced from now on"));
}

#[tokio::test]
async fn problems_are_kept_until_an_email_arrives() {
    // One address that is refused says nothing about the others.
    keeps_problems(Kind::Refuses, &["clean-up"]).await;
    keeps_problems(Kind::Slow, &["clean-up", "email"]).await;
}

async fn keeps_problems(kind: Kind, expected: &[&str]) {
    let (smtp, _) = mail_server(kind).await;
    let app = app_with(|config| config.smtp = Some(smtp)).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let fail = "INSERT INTO jobs (name, started_at, finished_at, failed, message)
                VALUES ('clean-up', 1, 2, 1, 'no luck')";
    sqlx::query(fail).execute(&app.db).await.unwrap();
    // Without a place for them, nothing makes backups anymore.
    let old = fail.replace("clean-up", "backup");
    sqlx::query(sqlx::AssertSqlSafe(old))
        .execute(&app.db)
        .await
        .unwrap();
    for _ in 0..4 {
        app.check_problems().await.unwrap();
    }
    let mailed: Option<i64> =
        sqlx::query_scalar("SELECT mailed_at FROM problems WHERE name = 'clean-up'")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert_eq!(mailed, None);
    // The app is the only place left to say so.
    let problems = anna.state().await["server"]["problems"].clone();
    let names: Vec<_> = problems
        .as_array()
        .unwrap()
        .iter()
        .map(|p| &p["name"])
        .collect();
    assert_eq!(names, expected);

    // Nor when nobody wants these.
    let input = json!({ "problem_emails": false });
    anna.ok("PATCH", "/admin/options", input).await;
    app.check_problems().await.unwrap();
}

/// Whoever can read the old address has nothing to do with the account anymore.
#[tokio::test]
async fn links_stop_working_when_the_address_changes() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let server = server_with(|config| config.smtp = Some(smtp)).await;
    let mut anna = server.register("anna", None).await;
    let mut visitor = server.client();
    let ask = json!({ "email": "anna@example.com" });
    visitor.ok("POST", "/auth/forgot", ask).await;
    let email = arrived(&inbox, 1).await;
    let new = json!({ "email": "new@example.com", "password": "correct horse" });
    anna.ok("POST", "/me/email", new).await;
    let body = json!({ "token": link(&email, "reset"), "password": "a new password" });
    visitor.err("POST", "/auth/reset", body, 400).await;
}

#[tokio::test]
async fn emails_can_be_turned_off_from_the_email() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| {
        config.smtp = Some(smtp);
        config.public_url = "https://todo.example.com".into();
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    anna.ok("PUT", "/me/notifications/email", NONE).await;
    // As it was before these links existed.
    sqlx::query("UPDATE notify_targets SET secret = ''")
        .execute(&app.db)
        .await
        .unwrap();
    let at = chrono::Utc::now() - chrono::Duration::minutes(2);
    let due = json!({
        "content": "Call the bank",
        "due_date": at.format("%Y-%m-%d").to_string(), "due_time": at.format("%H:%M").to_string(),
    });
    anna.ok("POST", "/tasks", due).await;
    sqlx::query("UPDATE notify_server SET checked_at = $1")
        .bind(chrono::Utc::now().timestamp_millis() - 300_000)
        .execute(&app.db)
        .await
        .unwrap();
    // Not before, as it would write that time as well.
    tokio::spawn(app.clone().send_notifications());
    hurry(&app).await;
    let email = arrived(&inbox, 1).await;
    let start = "\nList-Unsubscribe: <https://todo.example.com/api";
    let (_, rest) = email.split_once(start).expect(&email);
    let path = rest.split_once('>').unwrap().0.to_owned();
    assert!(email.contains("\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\n"));

    // Opening the link only asks, and needs no account.
    let mut visitor = server.client();
    let is_on = async |client: &mut Client<'_>| {
        let shown = client.ok("GET", "/me/notifications", NONE).await;
        shown["email"]["on"] == true
    };
    assert_eq!(visitor.call("GET", &path, NONE).await.0, 200);
    assert_eq!(visitor.call("POST", "/stop-mail/wrong", NONE).await.0, 200);
    assert!(is_on(&mut anna).await);
    for _ in 0..2 {
        assert_eq!(visitor.call("POST", &path, NONE).await.0, 200);
    }
    assert!(!is_on(&mut anna).await);
}

#[tokio::test]
async fn lists_link_to_every_task() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| config.smtp = Some(smtp)).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}/invites");
    let invite = anna
        .ok("POST", &path, json!({ "allow_signup": true }))
        .await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    let bob_id = id(&bob.state().await["user"]);
    bob.ok("PUT", "/me/notifications/email", NONE).await;
    let settings = json!({ "settings": { "notify_assigned": true, "accent": "rose" } });
    bob.ok("PATCH", "/me", settings).await;
    let mut ids = vec![];
    for n in 1..=7 {
        let task = json!({
            "content": format!("Paint wall {n}"), "project_id": project, "assignee_id": bob_id,
            "priority": 2, "due_date": "2020-01-01", "due_time": "09:30",
        });
        ids.push(id(&anna.ok("POST", "/tasks", task).await));
    }
    tokio::spawn(app.clone().send_notifications());
    hurry(&app).await;
    let email = arrived(&inbox, 1).await;
    assert!(
        email.contains("Subject: 7 tasks were assigned to you"),
        "{email}"
    );
    for id in ids {
        // In the text and in the page.
        let link = format!("http://localhost/today?task={id}");
        assert_eq!(email.matches(&link).count(), 2, "{email}");
    }
    let about = "Overdue · Wednesday 1 January 2020 at 09:30 · Home";
    assert_eq!(email.replace("=C2=B7", "·").matches(about).count(), 14);
    // In words, or as a dot in the page.
    assert_eq!(email.matches("High priority").count(), 7);
    assert_eq!(email.matches("title=\"Priority: High\"").count(), 7);
    // The color that Bob chose.
    assert!(email.contains("#b03468"));
}

#[tokio::test]
async fn overviews_offer_to_plan_the_day() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| config.smtp = Some(smtp)).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    anna.ok("PUT", "/me/notifications/email", NONE).await;
    let now = chrono::Utc::now();
    // The minutes before midnight are of another day.
    let time = now.format("%H:%M").to_string();
    if !("00:10".."23:55").contains(&time.as_str()) {
        return;
    }
    let today = now.format("%Y-%m-%d").to_string();
    for priority in [1, 2, 2, 4] {
        let task = json!({ "content": "Rake", "due_date": today, "priority": priority });
        anna.ok("POST", "/tasks", task).await;
    }
    tokio::spawn(app.clone().send_notifications());
    let mut minutes = 6;
    let mut overview = async |anna: &mut common::Client<'_>, count: usize, change: Value| {
        minutes -= 1;
        let at = (now - chrono::Duration::minutes(minutes)).format("%H:%M");
        let mut settings = json!({ "notify_overview": true, "notify_overview_at": at.to_string() });
        for (name, value) in change.as_object().unwrap() {
            settings[name] = value.clone();
        }
        let settings = json!({ "settings": settings });
        anna.ok("PATCH", "/me", settings).await;
        sqlx::query("UPDATE notify_server SET checked_at = $1")
            .bind(now.timestamp_millis() - 8 * 60_000)
            .execute(&app.db)
            .await
            .unwrap();
        hurry(&app).await;
        arrived(&inbox, count).await
    };
    let email = overview(&mut anna, 1, json!({})).await;
    assert!(email.contains("Subject: 4 tasks for today"), "{email}");
    assert_eq!(email.matches("http://localhost/plan").count(), 2, "{email}");
    // Every picture comes along once, and only those that are used.
    for (name, used) in [("priority-1", 1), ("priority-2", 2), ("priority-3", 0)] {
        let part = email.matches(&format!("Content-ID: <{name}>")).count();
        assert_eq!(part, used.min(1), "{name}: {email}");
        assert_eq!(email.matches(&format!("cid:{name}")).count(), used);
    }
    // Not when that is done, but the plan of another day doesn't count.
    let planned = |date: &str| json!({ "planned": { "date": date, "ids": [] } });
    let email = overview(&mut anna, 2, planned(&today)).await;
    assert!(!email.contains("/plan"), "{email}");
    let email = overview(&mut anna, 3, planned("2020-01-01")).await;
    assert!(email.contains("/plan"), "{email}");
    let email = overview(&mut anna, 4, json!({ "feature_plan": false })).await;
    assert!(!email.contains("/plan"), "{email}");
}

#[tokio::test]
async fn addresses_are_confirmed() {
    let (smtp, inbox) = mail_server(Kind::Plain).await;
    let app = app_with(|config| {
        config.smtp = Some(smtp);
        config.verify_email = true;
        config.open_signup = true;
    })
    .await;
    let server = Server(app.clone().router());
    // The first account doesn't wait for email, which may not be set up well yet.
    let mut anna = server.register("anna", None).await;
    let home = anna.project("Home").await;
    let path = format!("/projects/{home}/invites");
    let invite = anna
        .ok("POST", &path, json!({ "allow_signup": true }))
        .await;
    assert!(inbox.lock().unwrap().is_empty());

    let mut ben = server.client();
    assert_eq!(ben.ok("GET", "/auth", NONE).await["verify_email"], true);
    let input = json!({ "email": "ben@example.com", "name": "Ben", "password": "known to others", "invite": token(&invite) });
    let answer = ben.ok("POST", "/auth/register", input).await;
    assert_eq!(answer, json!({ "confirm": true }));
    assert_eq!(ben.cookie, "");
    let email = arrived(&inbox, 1).await;
    assert!(email.contains("RCPT TO:<ben@example.com>"));
    let first = link(&email, "confirm");
    let shown = ben.ok("GET", &format!("/auth/confirm/{first}"), NONE).await;
    assert_eq!(
        shown,
        json!({ "email": "ben@example.com", "name": "Ben", "new": true })
    );
    // There is no account yet, and a password is needed for it.
    let login = |email: &str, password: &str| json!({ "email": email, "password": password });
    let early = login("ben@example.com", "known to others");
    ben.err("POST", "/auth/login", early.clone(), 401).await;
    ben.err("POST", "/auth/confirm", json!({ "token": first }), 400)
        .await;
    let body = json!({ "token": first, "password": "only Ben knows" });
    let joined = ben.ok("POST", "/auth/confirm", body.clone()).await;
    assert_eq!(joined["project_id"], json!(home));
    assert_eq!(ben.state().await["user"]["is_admin"], false);
    ben.err("POST", "/auth/confirm", body, 400).await;
    server.client().err("POST", "/auth/login", early, 401).await;

    // Doesn't tell that there is an account, other than to who has the address.
    let again = json!({ "email": "ben@example.com", "name": "Eve", "password": "x" });
    let answer = server.client().ok("POST", "/auth/register", again).await;
    assert_eq!(answer, json!({ "confirm": true }));
    let email = arrived(&inbox, 2).await;
    assert!(email.contains("already") && !email.contains("/confirm/"));

    // A new address only counts once it's confirmed, and only the last one.
    let change = |email: &str| json!({ "email": email, "password": "only Ben knows" });
    let taken = change("anna@example.com");
    ben.err("POST", "/me/email", taken, 400).await;
    for (i, name) in ["typo", "benjamin"].iter().enumerate() {
        let to = change(&format!("{name}@example.com"));
        let answer = ben.ok("POST", "/me/email", to).await;
        assert_eq!(answer, json!({ "confirm": true }));
        arrived(&inbox, 3 + i).await;
    }
    assert_eq!(ben.state().await["user"]["email"], "ben@example.com");
    let typo = link(&arrived(&inbox, 3).await, "confirm");
    let mut elsewhere = server.client();
    elsewhere
        .err("POST", "/auth/confirm", json!({ "token": typo }), 400)
        .await;
    let email = arrived(&inbox, 4).await;
    assert!(email.contains("RCPT TO:<benjamin@example.com>"));
    let body = json!({ "token": link(&email, "confirm") });
    let answer = elsewhere.ok("POST", "/auth/confirm", body).await;
    assert_eq!(answer, json!({ "email": "benjamin@example.com" }));
    // That doesn't sign anyone in.
    assert_eq!(elsewhere.cookie, "");
    assert_eq!(ben.state().await["user"]["email"], "benjamin@example.com");
    let email = arrived(&inbox, 5).await;
    assert!(email.contains("RCPT TO:<ben@example.com>") && email.contains("changed"));

    // Another password stops what was started with the old one.
    ben.ok("POST", "/me/email", change("late@example.com"))
        .await;
    let late = link(&arrived(&inbox, 6).await, "confirm");
    let password = json!({ "current": "only Ben knows", "password": "a new password" });
    ben.ok("POST", "/me/password", password).await;
    ben.err("POST", "/auth/confirm", json!({ "token": late }), 400)
        .await;
    // An expired link doesn't work either.
    let new = json!({ "email": "cas@example.com", "name": "Cas" });
    let mut cas = server.client();
    cas.ok("POST", "/auth/register", new).await;
    let link = link(&arrived(&inbox, 7).await, "confirm");
    sqlx::query("UPDATE email_confirmations SET expires_at = 1")
        .execute(&app.db)
        .await
        .unwrap();
    cas.err("GET", &format!("/auth/confirm/{link}"), NONE, 400)
        .await;
}

#[tokio::test]
async fn addresses_are_not_confirmed_without_email() {
    let server = server_with(|config| {
        config.verify_email = true;
        config.open_signup = true;
    })
    .await;
    let mut anna = server.register("anna", None).await;
    assert_eq!(anna.ok("GET", "/auth", NONE).await["verify_email"], false);
    server.register("ben", None).await;
    let new = json!({ "email": "new@example.com", "password": "correct horse" });
    let answer = anna.ok("POST", "/me/email", new).await;
    assert_eq!(answer, json!({ "confirm": false }));
    assert_eq!(anna.state().await["user"]["email"], "new@example.com");
}

/// An address that doesn't exist is told right away.
#[tokio::test]
async fn says_when_a_link_could_not_be_sent() {
    let (smtp, _) = mail_server(Kind::Refuses).await;
    let server = server_with(|config| {
        config.smtp = Some(smtp);
        config.verify_email = true;
        config.open_signup = true;
    })
    .await;
    server.register("anna", None).await;
    let new = json!({ "email": "cas@example.com", "name": "Cas" });
    server
        .client()
        .err("POST", "/auth/register", new, 502)
        .await;
}
