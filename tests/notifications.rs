//! Notifications, sent to a server on this machine that acts as ntfy and as the
//! push service of a browser.

mod common;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode, Uri},
};
use common::{Client, Server, app_with, id, token};
use serde_json::{Value, json};
use wobbo::{App, config::Webhooks};

const NONE: Value = Value::Null;
// The browser in the example of RFC 8291.
const KEY: &str =
    "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4";
const SECRET: &str = "BTBZMqHH6r4Tts7J_aSIgg";

type Request = (String, HeaderMap, Bytes);

#[derive(Clone, Default)]
struct Receiver {
    url: String,
    got: Arc<Mutex<Vec<Request>>>,
    answers: Arc<Mutex<VecDeque<u16>>>,
}

impl Receiver {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let receiver = Self {
            url,
            ..Default::default()
        };
        let router = Router::new()
            .fallback(
                async |State(this): State<Self>, uri: Uri, headers: HeaderMap, body: Bytes| {
                    let request = (uri.path().to_owned(), headers, body);
                    this.got.lock().unwrap().push(request);
                    let status = this.answers.lock().unwrap().pop_front();
                    StatusCode::from_u16(status.unwrap_or(200)).unwrap()
                },
            )
            .with_state(receiver.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        receiver
    }

    /// Wait for this many requests, and take them.
    #[track_caller]
    fn take(&self, count: usize) -> impl Future<Output = Vec<Request>> {
        let at = std::panic::Location::caller();
        async move {
            for _ in 0..400 {
                if self.got.lock().unwrap().len() >= count {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let got = std::mem::take(&mut *self.got.lock().unwrap());
            assert_eq!(got.len(), count, "{at}: {got:?}");
            got
        }
    }

    /// The same for ntfy, as pairs of title and text.
    #[track_caller]
    fn texts(&self, count: usize) -> impl Future<Output = Vec<(String, String)>> {
        let got = self.take(count);
        async move {
            let text = |value: &Value| value.as_str().unwrap().to_owned();
            let bodies = got.await.into_iter().map(|(_, _, body)| {
                let body: Value = serde_json::from_slice(&body).unwrap();
                (text(&body["title"]), text(&body["message"]))
            });
            bodies.collect()
        }
    }

    async fn is_quiet(&self) -> bool {
        tokio::time::sleep(Duration::from_millis(400)).await;
        self.got.lock().unwrap().is_empty()
    }
}

async fn start(webhooks: Webhooks) -> (App, Server) {
    let app = app_with(|config| config.webhooks = webhooks).await;
    tokio::spawn(app.clone().send_notifications());
    // The first check is right after starting.
    for _ in 0..200 {
        let checked: i64 = sqlx::query_scalar("SELECT checked_at FROM notify_server")
            .fetch_one(&app.db)
            .await
            .unwrap();
        if checked > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    (app.clone(), Server(app.router()))
}

/// Look for reminders as if the last time was this many minutes ago.
async fn check(app: &App, minutes: i64) {
    let since = chrono::Utc::now().timestamp_millis() - minutes * 60_000;
    sqlx::query("UPDATE notify_server SET checked_at = $1")
        .bind(since)
        .execute(&app.db)
        .await
        .unwrap();
    app.queue_reminders().await.unwrap();
}

/// A task for this many minutes ago in some timezone.
fn ago(content: &str, minutes: i64, zone: chrono_tz::Tz) -> Value {
    let at = chrono::Utc::now().with_timezone(&zone) - chrono::Duration::minutes(minutes);
    json!({
        "content": content,
        "due_date": at.format("%Y-%m-%d").to_string(),
        "due_time": at.format("%H:%M").to_string(),
    })
}

fn with(mut task: Value, more: Value) -> Value {
    let more = more.as_object().unwrap().clone();
    task.as_object_mut().unwrap().extend(more);
    task
}

async fn ntfy(client: &mut Client<'_>, to: &Receiver) {
    let body = json!({ "url": format!("{}/tasks", to.url), "token": "tk_secret" });
    client.ok("PUT", "/me/notifications/ntfy", body).await;
}

async fn settings(client: &mut Client<'_>, settings: Value) {
    client
        .ok("PATCH", "/me", json!({ "settings": settings }))
        .await;
}

async fn my_id(client: &mut Client<'_>) -> String {
    id(&client.state().await["user"])
}

/// Two people that share a project.
async fn share(server: &Server) -> (Client<'_>, Client<'_>, String) {
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}/invites");
    let invite = token(
        &anna
            .ok("POST", &path, json!({ "allow_signup": true }))
            .await,
    );
    let bob = server.register("bob", Some(&invite)).await;
    (anna, bob, project)
}

const UTC: chrono_tz::Tz = chrono_tz::UTC;

#[tokio::test]
async fn reminds_when_a_task_is_due() {
    let (app, server) = start(Webhooks::Everyone).await;
    let to = Receiver::start().await;
    let mut anna = server.register("anna", None).await;
    let zone = chrono_tz::Asia::Tokyo;
    settings(&mut anna, json!({ "timezone": "Asia/Tokyo" })).await;
    ntfy(&mut anna, &to).await;
    let project = anna.project("Garden").await;
    let task = with(
        ago("Water plants", 2, zone),
        json!({ "project_id": project }),
    );
    let time = task["due_time"].as_str().unwrap().to_owned();
    let task = anna.task(task).await;
    // Before the last check, in the future, or in another timezone.
    anna.task(ago("Long ago", 30, zone)).await;
    anna.task(ago("Later", -5, zone)).await;
    anna.task(ago("Elsewhere", 2, UTC)).await;
    let done = anna.task(ago("Done", 2, zone)).await;
    anna.ok(
        "POST",
        &format!("/tasks/{done}/complete"),
        json!({ "today": "2026-01-01" }),
    )
    .await;
    anna.task(with(
        ago("Waits", 2, zone),
        json!({ "wait_until": "2999-01-01" }),
    ))
    .await;
    anna.task(with(
        ago("Blocked", 2, zone),
        json!({ "waits_for": task, "project_id": project }),
    ))
    .await;
    check(&app, 10).await;

    let got = to.take(1).await;
    let (path, headers, body) = &got[0];
    let body: Value = serde_json::from_slice(body).unwrap();
    assert_eq!(path, "/");
    assert_eq!(headers["authorization"], "Bearer tk_secret");
    assert_eq!(
        body,
        json!({
            "topic": "tasks",
            "title": "Water plants",
            "message": format!("{time} · Garden"),
            "click": format!("http://localhost/today?task={task}"),
            "tags": ["alarm_clock"],
        })
    );

    // Not again, also not after a restart or when it was reopened.
    check(&app, 10).await;
    anna.ok(
        "POST",
        &format!("/tasks/{task}/complete"),
        json!({ "today": "2026-01-01" }),
    )
    .await;
    anna.ok("POST", &format!("/tasks/{task}/reopen"), NONE)
        .await;
    check(&app, 10).await;
    assert!(to.is_quiet().await);

    // At most an hour late, however long the server was off.
    anna.task(ago("Too late", 90, zone)).await;
    check(&app, 10_000).await;
    assert_eq!(to.texts(1).await[0].0, "Long ago");

    settings(&mut anna, json!({ "notify_due": false })).await;
    anna.task(ago("Silent", 1, zone)).await;
    check(&app, 5).await;
    assert!(to.is_quiet().await);
}

#[tokio::test]
async fn reminds_who_it_is_for() {
    let (app, server) = start(Webhooks::Everyone).await;
    let (mut anna, mut bob, project) = share(&server).await;
    let (for_anna, for_bob) = (Receiver::start().await, Receiver::start().await);
    ntfy(&mut anna, &for_anna).await;
    ntfy(&mut bob, &for_bob).await;
    let bob_id = my_id(&mut bob).await;
    anna.task(with(
        ago("Anyone", 3, UTC),
        json!({ "project_id": project }),
    ))
    .await;
    anna.task(with(
        ago("Bob", 2, UTC),
        json!({ "project_id": project, "assignee_id": bob_id }),
    ))
    .await;
    anna.task(ago("Private", 1, UTC)).await;
    check(&app, 10).await;
    let titles =
        |texts: Vec<(String, String)>| -> Vec<_> { texts.into_iter().map(|t| t.0).collect() };
    assert_eq!(titles(for_anna.texts(2).await), ["Anyone", "Private"]);
    assert_eq!(titles(for_bob.texts(2).await), ["Anyone", "Bob"]);

    // Many at once are one notification.
    for i in 0..7 {
        anna.task(ago(&format!("Task {i}"), 1, UTC)).await;
    }
    check(&app, 5).await;
    assert_eq!(for_anna.texts(1).await[0].0, "7 tasks are due");

    // Archived projects are quiet, and so is an account that is disabled.
    anna.ok(
        "PATCH",
        &format!("/projects/{project}"),
        json!({ "archived": true }),
    )
    .await;
    bob.task(ago("Of Bob", 1, UTC)).await;
    anna.ok(
        "PATCH",
        &format!("/admin/users/{bob_id}"),
        json!({ "disabled": true }),
    )
    .await;
    anna.task(with(
        ago("Archived", 1, UTC),
        json!({ "project_id": project }),
    ))
    .await;
    check(&app, 5).await;
    assert!(for_anna.is_quiet().await && for_bob.is_quiet().await);
}

#[tokio::test]
async fn tells_what_others_do() {
    let (_, server) = start(Webhooks::Everyone).await;
    let (mut anna, mut bob, project) = share(&server).await;
    let to = Receiver::start().await;
    ntfy(&mut bob, &to).await;
    let bob_id = my_id(&mut bob).await;
    let task = json!({ "content": "Dishes", "project_id": project, "assignee_id": bob_id });
    let silent = anna.task(task.clone()).await;
    let comment = |text: &str| json!({ "content": text });
    anna.ok("POST", &format!("/tasks/{silent}/comments"), comment("Hi"))
        .await;

    settings(
        &mut bob,
        json!({ "notify_assigned": true, "notify_comments": true }),
    )
    .await;
    let id = anna.task(task.clone()).await;
    // Things that someone does themselves are no news.
    bob.task(task.clone()).await;
    let own = json!({ "content": "Of Bob", "project_id": project });
    let own = bob.task(own).await;
    bob.ok("POST", &format!("/tasks/{own}/comments"), comment("Mine"))
        .await;
    anna.ok("POST", &format!("/tasks/{own}/comments"), comment("Nice"))
        .await;
    let mut texts = to.texts(2).await;
    texts.sort();
    let text = |title: &str, body: &str| (title.to_owned(), body.to_owned());
    assert_eq!(
        texts,
        [
            text("Assigned to you by anna", "Dishes"),
            text("anna on “Of Bob”", "Nice"),
        ]
    );

    // Whatever changed before it is sent counts.
    anna.ok(
        "PATCH",
        &format!("/tasks/{id}"),
        json!({ "assignee_id": null }),
    )
    .await;
    anna.ok(
        "PATCH",
        &format!("/tasks/{id}"),
        json!({ "assignee_id": bob_id }),
    )
    .await;
    anna.ok(
        "PATCH",
        &format!("/tasks/{id}"),
        json!({ "assignee_id": null }),
    )
    .await;
    anna.ok("POST", &format!("/tasks/{own}/comments"), comment("Secret"))
        .await;
    anna.ok(
        "DELETE",
        &format!("/projects/{project}/members/{bob_id}"),
        NONE,
    )
    .await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(to.is_quiet().await);
}

#[tokio::test]
async fn tries_again_later() {
    let (app, server) = start(Webhooks::Everyone).await;
    let to = Receiver::start().await;
    let mut anna = server.register("anna", None).await;
    ntfy(&mut anna, &to).await;
    to.answers.lock().unwrap().push_back(500);
    anna.task(ago("Tea", 1, UTC)).await;
    check(&app, 5).await;
    to.take(1).await;
    let problem = async |client: &mut Client<'_>| {
        let status = client.ok("GET", "/me/notifications", NONE).await;
        status["ntfy"]["problem"].clone()
    };
    for _ in 0..100 {
        if !problem(&mut anna).await.is_null() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(problem(&mut anna).await, "Answered with status 500");
    let (attempts, next_at): (i64, i64) =
        sqlx::query_as("SELECT attempts, next_at FROM notify_queue")
            .fetch_one(&app.db)
            .await
            .unwrap();
    assert!(attempts == 1 && next_at > chrono::Utc::now().timestamp_millis() + 5000);
    // Skip the wait.
    sqlx::query("UPDATE notify_queue SET next_at = 0")
        .execute(&app.db)
        .await
        .unwrap();
    anna.task(json!({ "content": "Something else" })).await;
    assert_eq!(to.texts(1).await[0].0, "Tea");
    let mut left = 1;
    for _ in 0..100 {
        left = sqlx::query_scalar("SELECT COUNT(*) FROM notify_queue")
            .fetch_one(&app.db)
            .await
            .unwrap();
        if left == 0i64 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(left, 0);
    assert_eq!(problem(&mut anna).await, NONE);
}

#[tokio::test]
async fn ntfy_is_set_up_with_care() {
    let (_, server) = start(Webhooks::Admins).await;
    let to = Receiver::start().await;
    let (mut anna, mut bob, _) = share(&server).await;
    let path = "/me/notifications/ntfy";
    let test = "/me/notifications/ntfy/test";
    anna.err("POST", test, NONE, 404).await;
    for url in ["ntfy.sh/a", "https://ntfy.sh/", "http://169.254.169.254/a"] {
        anna.err("PUT", path, json!({ "url": url }), 400).await;
    }
    // Only administrators can reach the network of the server.
    let url = format!("{}/tasks", to.url);
    bob.err("PUT", path, json!({ "url": url }), 400).await;
    bob.ok(
        "PUT",
        path,
        json!({ "url": url.replace("127.0.0.1", "localhost") }),
    )
    .await;
    let result = bob.ok("POST", test, NONE).await;
    assert_eq!(result["error"], "This address can't be used on this server");
    assert!(to.is_quiet().await);

    ntfy(&mut anna, &to).await;
    assert_eq!(anna.ok("POST", test, NONE).await["error"], NONE);
    assert_eq!(to.texts(1).await[0].0, "It works");
    // The token is kept for another topic, but not given to another server.
    let another = json!({ "url": format!("{}/another", to.url) });
    anna.ok("PUT", path, another).await;
    to.answers.lock().unwrap().push_back(403);
    let result = anna.ok("POST", test, NONE).await;
    assert_eq!(result["error"], "Answered with status 403");
    assert_eq!(to.take(1).await[0].1["authorization"], "Bearer tk_secret");
    let status = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["ntfy"]["has_token"], true);
    assert!(!status.to_string().contains("tk_secret"));
    let elsewhere = json!({ "url": "https://ntfy.example.com/tasks" });
    anna.ok("PUT", path, elsewhere).await;
    let status = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["ntfy"]["has_token"], false);
    anna.ok("DELETE", path, NONE).await;
    let status = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["ntfy"], NONE);
}

#[tokio::test]
async fn can_be_turned_off() {
    let (_, server) = start(Webhooks::Off).await;
    let mut anna = server.register("anna", None).await;
    let status = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["allowed"], false);
    let body = json!({ "url": "https://ntfy.example.com/tasks" });
    anna.err("PUT", "/me/notifications/ntfy", body, 403).await;
}

#[tokio::test]
async fn pushes_to_browsers() {
    let (app, server) = start(Webhooks::Everyone).await;
    let to = Receiver::start().await;
    let mut anna = server.register("anna", None).await;
    let key = anna.ok("GET", "/me/notifications", NONE).await["push_key"].clone();
    let again = anna.ok("GET", "/me/notifications", NONE).await["push_key"].clone();
    assert_eq!(key, again);
    let path = "/me/notifications/push";
    let browser = |name: &str| json!({ "endpoint": format!("{}/{name}", to.url), "p256dh": KEY, "auth": SECRET });
    let broken = with(browser("a"), json!({ "auth": "short" }));
    anna.err("PUT", path, broken, 400).await;
    anna.ok("PUT", path, browser("a")).await;
    anna.ok("PUT", path, browser("a")).await;
    let mut phone = server.client();
    let sign_in = json!({ "email": "anna@example.com", "password": "correct horse" });
    phone.ok("POST", "/auth/login", sign_in.clone()).await;
    phone.ok("PUT", path, browser("b")).await;

    anna.task(ago("Tea", 1, UTC)).await;
    check(&app, 5).await;
    let mut got = to.take(2).await;
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!([&got[0].0, &got[1].0], ["/a", "/b"]);
    let (_, headers, body) = &got[0];
    assert_eq!(headers["content-encoding"], "aes128gcm");
    assert_eq!(headers["ttl"], "3600");
    let authorization = headers["authorization"].to_str().unwrap();
    assert!(authorization.starts_with("vapid t=ey"));
    assert!(authorization.ends_with(&format!(", k={}", key.as_str().unwrap())));
    // Whether it can be read is tested in `push.rs`.
    assert!(body.len() > 86 && !body.windows(3).any(|part| part == b"Tea"));

    // Nothing for a browser that was signed out.
    phone.ok("POST", "/auth/logout", NONE).await;
    anna.task(ago("Coffee", 1, UTC)).await;
    // The browser has no subscription anymore, so it isn't tried again.
    to.answers.lock().unwrap().push_back(410);
    check(&app, 5).await;
    assert_eq!(to.take(1).await[0].0, "/a");
    for _ in 0..100 {
        let status = anna.ok("GET", "/me/notifications", NONE).await;
        if status["browsers"] == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let status = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["browsers"], 0);

    // Someone else uses the same browser from now on.
    anna.ok("PUT", path, browser("a")).await;
    let invite = token(&anna.ok("POST", "/invites", NONE).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    bob.ok("PUT", path, browser("a")).await;
    let status = anna.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["browsers"], 0);
    bob.ok("DELETE", path, NONE).await;
    let status = bob.ok("GET", "/me/notifications", NONE).await;
    assert_eq!(status["browsers"], 0);
}
