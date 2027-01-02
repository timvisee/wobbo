//! Deleting your own account, and what administrators see about the server.

mod common;

use std::time::Duration;

use common::*;
use serde_json::{Value, json};
use wobbo::config::{Security, SmtpConfig};

const NONE: Value = Value::Null;

async fn join<'a>(server: &'a Server, host: &mut Client<'_>, name: &str) -> Client<'a> {
    let invite = token(&host.ok("POST", "/invites", NONE).await);
    server.register(name, Some(&invite)).await
}

async fn share(owner: &mut Client<'_>, project: &str, other: &mut Client<'_>) {
    let path = format!("/projects/{project}/invites");
    let invite = token(&owner.ok("POST", &path, NONE).await);
    other
        .ok("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;
}

fn projects(state: &Value) -> Vec<(String, String)> {
    let projects = state["projects"].as_array().unwrap().iter();
    projects
        .filter(|project| project["is_inbox"] == false)
        .map(|project| {
            let text = |key: &str| project[key].as_str().unwrap().to_owned();
            (text("name"), text("owner_id"))
        })
        .collect()
}

#[tokio::test]
async fn someone_can_delete_their_account() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut ben = join(&server, &mut anna, "ben").await;
    let mut cleo = join(&server, &mut anna, "cleo").await;
    let own = ben.project("Own").await;
    let shared = ben.project("Shared").await;
    // With someone who can't sign in anymore, so nobody is left to use it.
    let mut dirk = join(&server, &mut anna, "dirk").await;
    let stuck = ben.project("Stuck").await;
    share(&mut ben, &stuck, &mut dirk).await;
    let dirk_id = dirk.state().await["user"]["id"].clone();
    let path = format!("/admin/users/{}", dirk_id.as_str().unwrap());
    anna.ok("PATCH", &path, json!({ "disabled": true })).await;
    share(&mut ben, &shared, &mut cleo).await;
    share(&mut ben, &shared, &mut anna).await;
    let kept = ben
        .task(json!({ "content": "Stays", "project_id": shared }))
        .await;
    let ben_id = ben.state().await["user"]["id"].clone();
    let path = format!("/tasks/{kept}");
    ben.ok("PATCH", &path, json!({ "assignee_id": ben_id }))
        .await;
    ben.task(json!({ "content": "Goes", "project_id": own }))
        .await;
    ben.task(json!({ "content": "Goes too" })).await;
    // A project of someone else, which stays theirs.
    let theirs = cleo.project("Theirs").await;
    share(&mut cleo, &theirs, &mut ben).await;

    assert_eq!(
        ben.ok("GET", "/me/delete", NONE).await,
        json!({
            "last_admin": false,
            "needs_password": true,
            "projects": 2,
            "open_tasks": 2,
            "passed_on": [{ "name": "Shared", "to": "anna" }],
        })
    );

    ben.err("POST", "/me/delete", json!({}), 400).await;
    ben.err("POST", "/me/delete", json!({ "password": "wrong" }), 400)
        .await;
    // The address is no way around the password.
    ben.err(
        "POST",
        "/me/delete",
        json!({ "email": "ben@example.com" }),
        400,
    )
    .await;
    let session = ben.cookie.clone();
    ben.ok("POST", "/me/delete", json!({ "password": "correct horse" }))
        .await;
    assert_eq!(ben.cookie, "session=");
    ben.cookie = session;
    ben.err("GET", "/state", NONE, 401).await;
    let login = json!({ "email": "ben@example.com", "password": "correct horse" });
    ben.err("POST", "/auth/login", login, 401).await;

    let state = anna.state().await;
    let anna_id = state["user"]["id"].as_str().unwrap().to_owned();
    assert_eq!(projects(&state), [("Shared".to_owned(), anna_id)]);
    assert_eq!(anna.find(&kept).await.unwrap()["content"], "Stays");
    assert_eq!(projects(&cleo.state().await).len(), 2);
    // Also what happened to the tasks by leaving.
    let history = format!("/tasks/{kept}/activity");
    let history = anna.ok("GET", &history, NONE).await;
    assert_eq!(
        history["entries"][0]["changes"]["assignee_id"]["to"],
        json!(null)
    );
    let log = anna.ok("GET", "/admin/log?q=own%20account", NONE).await;
    assert_eq!(log["entries"][0]["user_email"], "ben@example.com");
    // The address is free again.
    join(&server, &mut anna, "ben").await;
}

#[tokio::test]
async fn an_administrator_has_to_stay() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let password = json!({ "password": "correct horse" });
    // Or whoever comes next would become administrator.
    anna.err("POST", "/me/delete", password.clone(), 400).await;
    let mut ben = join(&server, &mut anna, "ben").await;
    let preview = anna.ok("GET", "/me/delete", NONE).await;
    assert_eq!(preview["last_admin"], true);
    anna.err("POST", "/me/delete", password.clone(), 400).await;

    let id = ben.state().await["user"]["id"].clone();
    let path = format!("/admin/users/{}", id.as_str().unwrap());
    anna.ok("PATCH", &path, json!({ "is_admin": true })).await;
    let preview = anna.ok("GET", "/me/delete", NONE).await;
    assert_eq!(preview["last_admin"], false);
    anna.ok("POST", "/me/delete", password.clone()).await;
    ben.err("POST", "/me/delete", password, 400).await;
}

#[tokio::test]
async fn without_passwords_the_address_confirms() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let mut ben = join(&server, &mut anna, "ben").await;
    // As for someone who only uses single sign-on.
    sqlx::query("UPDATE users SET password_hash = NULL WHERE email = 'ben@example.com'")
        .execute(&app.db)
        .await
        .unwrap();
    let preview = ben.ok("GET", "/me/delete", NONE).await;
    assert_eq!(preview["needs_password"], false);
    let wrong = json!({ "email": "anna@example.com" });
    ben.err("POST", "/me/delete", wrong, 400).await;
    let right = json!({ "email": " Ben@example.com" });
    ben.ok("POST", "/me/delete", right).await;
    ben.err("GET", "/state", NONE, 401).await;
}

#[tokio::test]
async fn tells_administrators_how_email_is_doing() {
    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = nobody.local_addr().unwrap().port();
    drop(nobody);
    let server = server_with(|config| {
        config.smtp = Some(SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            security: Security::None,
            login: None,
            from: "Tasks <todo@example.com>".parse().unwrap(),
            timeout: Duration::from_secs(5),
        })
    })
    .await;
    let mut anna = server.register("anna", None).await;
    let mut health = async || {
        let shown = anna.ok("GET", "/admin/statistics?today=0", NONE).await;
        let mail = shown["server"]["mail"].clone();
        (mail, anna.call("POST", "/admin/mail/test", NONE).await.0)
    };
    let (mail, sent) = health().await;
    assert_eq!(
        mail,
        json!({ "host": "127.0.0.1", "from": "todo@example.com", "problem": null })
    );
    assert_eq!(sent, 400);
    let (mail, _) = health().await;
    assert!(mail["problem"]["at"].as_i64().unwrap() > 0);
    assert!(!mail["problem"]["message"].as_str().unwrap().is_empty());
}
