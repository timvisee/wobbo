//! Syncing with an account at another app, which is imitated here.

mod common;

use std::sync::{Arc, Mutex};

use axum::{
    Form, Json, Router, extract::State, http::HeaderMap, response::IntoResponse, routing::post,
};
use common::{Client, Server, app_with};
use serde_json::{Value, json};
use wobbo::App;

/// What the other app answers next, and which requests it got.
#[derive(Clone, Default)]
struct Other(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    /// Everything there is.
    full: Value,
    changes: Vec<Value>,
    asked: Vec<String>,
    status: Option<u16>,
    account: String,
}

impl Other {
    async fn start() -> (Self, String) {
        let other = Self::default();
        other.0.lock().unwrap().account = "me".into();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let router = Router::new().route("/sync", post(answer));
        let router = router.with_state(other.clone());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (other, url)
    }

    fn set(&self, full: Value) {
        self.0.lock().unwrap().full = full;
    }

    /// Tell about this the next time.
    fn change(&self, change: Value) {
        self.0.lock().unwrap().changes.push(change);
    }

    fn fail(&self, status: Option<u16>) {
        self.0.lock().unwrap().status = status;
    }

    fn asked(&self) -> Vec<String> {
        std::mem::take(&mut self.0.lock().unwrap().asked)
    }
}

async fn answer(
    State(other): State<Other>,
    headers: HeaderMap,
    Form(form): Form<Vec<(String, String)>>,
) -> axum::response::Response {
    let mut other = other.0.lock().unwrap();
    // Never change anything there.
    assert!(form.iter().all(|(name, _)| name != "commands"));
    let cursor = form.iter().find(|(name, _)| name == "sync_token").unwrap();
    other.asked.push(cursor.1.clone());
    if let Some(status) = other.status {
        let status = axum::http::StatusCode::from_u16(status).unwrap();
        let body = json!({ "error_extra": { "retry_after": 7 } });
        return (status, Json(body)).into_response();
    }
    if headers["authorization"] != "Bearer secret" {
        return (axum::http::StatusCode::UNAUTHORIZED, "no").into_response();
    }
    let mut answer = match cursor.1.as_str() {
        "*" => other.full.clone(),
        _ if other.changes.is_empty() => json!({}),
        _ => other.changes.remove(0),
    };
    let count = other.asked.len();
    answer["sync_token"] = json!(format!("t{count}"));
    answer["user"] = json!({ "id": other.account, "email": "anna@example.net" });
    Json(answer).into_response()
}

fn item(id: &str, project: &str, name: &str) -> Value {
    json!({ "id": id, "project_id": project, "content": name, "description": "", "priority": 1,
        "due": null, "deadline": null, "section_id": null, "parent_id": null, "responsible_uid": null, "labels": [], "checked": false, "is_deleted": false, "child_order": 1 })
}

/// The same with some fields changed.
fn with(mut item: Value, changes: Value) -> Value {
    for (name, value) in changes.as_object().unwrap() {
        item[name] = value.clone();
    }
    item
}

fn everything() -> Value {
    json!({
        "projects": [
            { "id": "in", "name": "Inbox", "inbox_project": true, "child_order": 0 },
            { "id": "p", "name": "Garden", "color": "green", "view_style": "board", "child_order": 1 },
            { "id": "q", "name": "Work", "child_order": 2 },
        ],
        "sections": [{ "id": "s", "project_id": "p", "name": "Later", "section_order": 1 }],
        "items": [
            with(item("2", "p", "Leaves"), json!({ "parent_id": "1" })),
            with(item("1", "p", "Rake"), json!({ "priority": 4, "labels": ["outside"], "section_id": "s",
                "due": { "date": "2027-03-01", "string": "every month", "is_recurring": true } })),
            with(item("3", "p", "Water"), json!({ "due": { "date": "2027-03-02T15:30:00", "is_recurring": false } })),
            item("4", "q", "Report"),
            item("5", "in", "Call"),
        ],
        "notes": [{ "id": "n", "item_id": "1", "content": "With gloves" }],
    })
}

async fn start(change: impl FnOnce(&mut wobbo::config::Config)) -> (App, Server, Other) {
    let (other, url) = Other::start().await;
    other.set(everything());
    let app = app_with(|config| {
        config.sync_api = url;
        change(config);
    })
    .await;
    (app.clone(), Server(app.router()), other)
}

async fn set_up(client: &mut Client<'_>, projects: &[&str]) {
    let input =
        json!({ "token": "secret", "projects": projects, "new_projects": false, "deletes": true });
    client.ok("PUT", "/me/sync", input).await;
}

/// Ask right away what changed.
async fn sync(app: &App, client: &mut Client<'_>) {
    client
        .ok("PATCH", "/me/sync", json!({ "action": "now" }))
        .await;
    app.sync_now().await.unwrap();
}

async fn task(client: &mut Client<'_>, name: &str) -> Value {
    let state = client.ok("GET", "/state", Value::Null).await;
    let tasks = state["tasks"].as_array().unwrap();
    let found = tasks.iter().find(|task| task["content"] == name);
    found.cloned().unwrap_or_default()
}

async fn names(client: &mut Client<'_>) -> Vec<String> {
    let state = client.ok("GET", "/state", Value::Null).await;
    let tasks = state["tasks"].as_array().unwrap();
    let mut names: Vec<_> = tasks
        .iter()
        .map(|task| task["content"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

#[tokio::test]
async fn takes_over_everything_and_changes() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    assert_eq!(anna.ok("GET", "/me/sync", Value::Null).await, Value::Null);
    let found = anna
        .ok("POST", "/me/sync/look", json!({ "token": "secret" }))
        .await;
    assert_eq!(found["account"], "anna@example.net");
    assert_eq!(found["projects"][1]["tasks"], 3);
    anna.err("POST", "/me/sync/look", json!({ "token": "wrong" }), 400)
        .await;
    set_up(&mut anna, &["in", "p"]).await;
    app.sync_now().await.unwrap();

    assert_eq!(names(&mut anna).await, ["Call", "Leaves", "Rake", "Water"]);
    let rake = task(&mut anna, "Rake").await;
    assert_eq!(rake["priority"], 1);
    assert_eq!(rake["due_date"], "2027-03-01");
    assert!(rake["recurrence"].as_str().unwrap().contains("MONTHLY"));
    assert_eq!(rake["labels"], json!(["outside"]));
    assert!(rake["section_id"].is_string());
    assert_eq!(task(&mut anna, "Leaves").await["parent_id"], rake["id"]);
    assert_eq!(task(&mut anna, "Water").await["due_time"], "15:30");
    let comments = anna
        .ok(
            "GET",
            &format!("/tasks/{}/comments", rake["id"].as_str().unwrap()),
            Value::Null,
        )
        .await;
    assert_eq!(comments[0]["content"], "With gloves");

    // Only what changed there is taken over, the rest stays as it is here.
    let id = rake["id"].as_str().unwrap();
    let here = json!({ "content": "Rake it", "labels": ["outside", "mine"] });
    anna.ok("PATCH", &format!("/tasks/{id}"), here).await;
    let water = with(item("3", "p", "Water it"), json!({ "section_id": "s" }));
    other.change(json!({ "items": [
        with(item("1", "p", "Rake"), json!({ "priority": 2, "labels": ["tools"], "section_id": "s" })),
        water,
        with(item("5", "in", "Call"), json!({ "checked": true, "completed_at": "2026-12-01T10:00:00Z" })),
        item("6", "p", "Mow"),
        item("7", "q", "Not this one"),
    ] }));
    sync(&app, &mut anna).await;
    let rake = task(&mut anna, "Rake it").await;
    assert_eq!(rake["priority"], 3);
    assert_eq!(rake["labels"], json!(["mine", "tools"]));
    assert_eq!(rake["due_date"], Value::Null);
    let water = task(&mut anna, "Water it").await;
    assert_eq!(water["section_id"], rake["section_id"]);
    assert_eq!(
        names(&mut anna).await,
        ["Leaves", "Mow", "Rake it", "Water it"]
    );

    // Completed by mistake, deleted, and moved out of a parent.
    other.change(json!({ "items": [
        item("5", "in", "Call"),
        with(item("6", "p", "Mow"), json!({ "is_deleted": true })),
        item("2", "p", "Leaves"),
    ] }));
    sync(&app, &mut anna).await;
    assert_eq!(
        names(&mut anna).await,
        ["Call", "Leaves", "Rake it", "Water it"]
    );
    assert_eq!(task(&mut anna, "Leaves").await["parent_id"], Value::Null);

    // The same again does nothing, and shows how it went.
    other.change(json!({ "items": [item("5", "in", "Call")] }));
    sync(&app, &mut anna).await;
    let status = anna.ok("GET", "/me/sync", Value::Null).await;
    assert_eq!(status["state"], "on");
    assert_eq!(status["log"].as_array().unwrap().len(), 3);
    assert_eq!(status["log"][0]["text"], "Tasks: 2 changed, 1 deleted");
    assert!(!status.to_string().contains("secret"));
}

#[tokio::test]
async fn follows_a_section_that_moves_to_another_project() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p", "q"]).await;
    app.sync_now().await.unwrap();
    let before = task(&mut anna, "Rake").await;
    other.change(json!({
        "sections": [{ "id": "s", "project_id": "q", "name": "Later", "section_order": 1 }],
        "items": [with(item("1", "q", "Rake"), json!({ "section_id": "s" }))],
    }));
    sync(&app, &mut anna).await;
    let rake = task(&mut anna, "Rake").await;
    assert_ne!(rake["project_id"], before["project_id"]);
    assert_ne!(rake["section_id"], before["section_id"]);
    let place = |state: &Value, id: &Value| {
        let sections = state["sections"].as_array().unwrap();
        let section = sections.iter().find(|section| section["id"] == *id);
        section.unwrap().clone()
    };
    let state = anna.ok("GET", "/state", Value::Null).await;
    let section = place(&state, &rake["section_id"]);
    assert_eq!(section["project_id"], rake["project_id"]);
    assert_eq!(section["name"], "Later");
    // What is new in there goes along.
    other.change(json!({ "items": [with(item("8", "q", "New"), json!({ "section_id": "s" }))] }));
    sync(&app, &mut anna).await;
    let new = task(&mut anna, "New").await;
    assert_eq!(new["section_id"], rake["section_id"]);
}

#[tokio::test]
async fn adds_projects_later_without_missing_anything() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    other.asked();
    other
        .change(json!({ "items": [with(item("3", "p", "Water"), json!({ "is_deleted": true }))] }));
    set_up(&mut anna, &["p", "q"]).await;
    assert!(names(&mut anna).await.contains(&"Water".to_owned()));
    // It goes on from before after that, as loading everything doesn't tell what is gone.
    app.sync_now().await.unwrap();
    app.sync_now().await.unwrap();
    let asked = other.asked();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[1], "*");
    assert_ne!(asked[2], "*");
    assert!(names(&mut anna).await.contains(&"Report".to_owned()));
    assert!(!names(&mut anna).await.contains(&"Water".to_owned()));

    // A project that is new there only joins if they want that.
    other.change(
        json!({ "projects": [{ "id": "r", "name": "New" }], "items": [item("8", "r", "First")] }),
    );
    sync(&app, &mut anna).await;
    assert_eq!(task(&mut anna, "First").await, Value::Null);
    let input = json!({ "projects": ["p", "q"], "new_projects": true, "deletes": false });
    anna.ok("PUT", "/me/sync", input).await;
    other.change(
        json!({ "projects": [{ "id": "z", "name": "Newer" }], "items": [item("9", "z", "Second"),
        with(item("4", "q", "Report"), json!({ "is_deleted": true })), item("1", "r", "Rake")] }),
    );
    app.sync_now().await.unwrap();
    assert!(task(&mut anna, "Second").await["id"].is_string());
    // Deleting is off, and one went to a project that isn't followed.
    assert!(task(&mut anna, "Report").await["id"].is_string());
    let rake = task(&mut anna, "Rake").await;
    other.change(json!({ "items": [with(item("1", "q", "Rake more"), json!({}))] }));
    sync(&app, &mut anna).await;
    let moved = task(&mut anna, "Rake more").await;
    assert_eq!(moved["id"], rake["id"]);
    assert_eq!(
        moved["project_id"],
        task(&mut anna, "Report").await["project_id"]
    );
}

#[tokio::test]
async fn recognizes_what_was_imported_or_deleted_here() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    let id = uuid::Uuid::new_v4().to_string();
    let import = json!({ "projects": [{ "id": id, "name": "My garden", "key": "csv:p", "inbox": false,
        "color": "teal", "layout": "list", "archived": false, "sections": [], "tasks": [
            { "task": { "content": "Rake" }, "comments": [], "source": "1" },
            { "task": { "content": "Water" }, "comments": [], "source": "3" },
        ] }] });
    anna.ok("POST", "/import", import).await;
    let water = task(&mut anna, "Water").await;
    anna.ok(
        "DELETE",
        &format!("/tasks/{}", water["id"].as_str().unwrap()),
        Value::Null,
    )
    .await;
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    assert_eq!(names(&mut anna).await, ["Leaves", "Rake"]);
    let state = anna.ok("GET", "/state", Value::Null).await;
    assert_eq!(state["projects"].as_array().unwrap().len(), 2);
    // It doesn't come back when it changes either.
    other.change(json!({ "items": [item("3", "p", "Water more")] }));
    sync(&app, &mut anna).await;
    assert_eq!(names(&mut anna).await, ["Leaves", "Rake"]);
}

#[tokio::test]
async fn stops_and_tells_when_something_is_wrong() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    let many: Vec<_> = (0..30)
        .map(|i| item(&format!("m{i}"), "p", &format!("Task {i}")))
        .collect();
    let mut full = everything();
    full["items"] = json!(many);
    other.set(full);
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    assert_eq!(names(&mut anna).await.len(), 30);

    // This may be a mistake there.
    let gone: Vec<_> = many
        .iter()
        .map(|i| with(i.clone(), json!({ "is_deleted": true })))
        .collect();
    other.change(json!({ "items": gone }));
    other.change(json!({ "items": gone }));
    sync(&app, &mut anna).await;
    assert_eq!(names(&mut anna).await.len(), 30);
    let status = anna.ok("GET", "/me/sync", Value::Null).await;
    assert_eq!(status["state"], "held");
    let notices = anna.ok("GET", "/notices", Value::Null).await;
    assert_eq!(notices["items"][0]["kind"], "sync");
    anna.ok("PATCH", "/me/sync", json!({ "action": "confirm" }))
        .await;
    // It's solved, so there is nothing to look at anymore.
    assert_eq!(problems(&mut anna).await, 0);
    app.sync_now().await.unwrap();
    assert_eq!(names(&mut anna).await.len(), 0);

    // Nothing to worry about yet.
    other.fail(Some(500));
    sync(&app, &mut anna).await;
    let status = anna.ok("GET", "/me/sync", Value::Null).await;
    assert_eq!(status["state"], "on");
    assert!(status["problem"].as_str().unwrap().contains("500"));
    other.fail(Some(429));
    sync(&app, &mut anna).await;
    other.fail(Some(401));
    sync(&app, &mut anna).await;
    let status = anna.ok("GET", "/me/sync", Value::Null).await;
    assert_eq!(status["state"], "failed");
    let notices = anna.ok("GET", "/notices", Value::Null).await;
    assert_eq!(notices["items"].as_array().unwrap().len(), 1);
    other.asked();
    app.sync_now().await.unwrap();
    assert!(other.asked().is_empty());

    // The key can be entered again, but not one of another account.
    other.fail(None);
    set_up(&mut anna, &["p"]).await;
    assert_eq!(anna.ok("GET", "/me/sync", Value::Null).await["state"], "on");
}

#[tokio::test]
async fn pauses_and_forgets() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    other.asked();
    anna.ok("PATCH", "/me/sync", json!({ "action": "pause" }))
        .await;
    anna.err("PATCH", "/me/sync", json!({ "action": "now" }), 409)
        .await;
    app.sync_now().await.unwrap();
    assert!(other.asked().is_empty());
    anna.ok("PATCH", "/me/sync", json!({ "action": "resume" }))
        .await;

    // Nothing happens during maintenance, and it goes on afterwards.
    app.set_maintenance(true, "").await.unwrap();
    app.sync_now().await.unwrap();
    assert!(other.asked().is_empty());
    app.set_maintenance(false, "").await.unwrap();
    app.sync_now().await.unwrap();
    assert_eq!(other.asked().len(), 1);

    anna.ok("DELETE", "/me/sync", Value::Null).await;
    assert_eq!(anna.ok("GET", "/me/sync", Value::Null).await, Value::Null);
    assert_eq!(names(&mut anna).await.len(), 3);
    // Starting again doesn't add everything twice.
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    assert_eq!(names(&mut anna).await.len(), 3);
}

#[tokio::test]
async fn needs_a_place_for_the_secret() {
    let (_, server, _) = start(|config| config.secret_key = None).await;
    let mut anna = server.register("anna", None).await;
    anna.err("POST", "/me/sync/look", json!({ "token": "secret" }), 400)
        .await;
}

/// With this many tasks, called "Task 0" and so on, all synced.
async fn with_tasks(count: usize) -> (App, Server, Other) {
    let (app, server, other) = start(|_| {}).await;
    let mut full = everything();
    full["items"] = (0..count)
        .map(|i| item(&format!("m{i}"), "p", &format!("Task {i}")))
        .collect();
    full["notes"] = json!([]);
    other.set(full);
    (app, server, other)
}

fn all_with(range: std::ops::Range<usize>, change: Value) -> Value {
    let items: Vec<_> = range
        .map(|i| {
            with(
                item(&format!("m{i}"), "p", &format!("Task {i}")),
                change.clone(),
            )
        })
        .collect();
    json!({ "items": items })
}

async fn state_of(client: &mut Client<'_>) -> String {
    let status = client.ok("GET", "/me/sync", Value::Null).await;
    status["state"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn never_empties_an_account_by_itself() {
    let gone = json!({ "is_deleted": true });
    let done = json!({ "checked": true });
    let renamed = json!({ "content": "x" });
    // Of any size, all at once.
    for (count, change) in [
        (3, &gone),
        (8, &gone),
        (400, &gone),
        (12, &done),
        (400, &done),
        (12, &renamed),
        (400, &renamed),
    ] {
        let (app, server, other) = with_tasks(count).await;
        let mut anna = server.register("anna", None).await;
        set_up(&mut anna, &["p"]).await;
        app.sync_now().await.unwrap();
        let before = names(&mut anna).await;
        assert_eq!(before.len(), count);
        // It asks as often as it takes.
        for _ in 0..3 {
            other.change(all_with(0..count, change.clone()));
            sync(&app, &mut anna).await;
            assert_eq!(state_of(&mut anna).await, "held", "{count} {change}");
            assert_eq!(names(&mut anna).await, before);
            // Pausing and going on is no way around it.
            for action in ["pause", "resume"] {
                anna.ok("PATCH", "/me/sync", json!({ "action": action }))
                    .await;
            }
        }
    }
}

#[tokio::test]
async fn counts_what_goes_bit_by_bit() {
    let (app, server, other) = with_tasks(100).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    let mut gone = 0;
    while gone < 100 {
        other.change(all_with(gone..gone + 2, json!({ "is_deleted": true })));
        sync(&app, &mut anna).await;
        if state_of(&mut anna).await == "held" {
            break;
        }
        gone += 2;
    }
    assert_eq!(names(&mut anna).await.len(), 90);

    // Saying that it's fine is only about what it asked.
    let status = anna.ok("GET", "/me/sync", Value::Null).await;
    assert_eq!(status["asked"]["deleted"], 2);
    let problem = status["problem"].as_str().unwrap();
    assert!(problem.contains("delete 2 tasks here, such as “Task 10”"));
    other.change(all_with(10..80, json!({ "is_deleted": true })));
    anna.ok("PATCH", "/me/sync", json!({ "action": "confirm" }))
        .await;
    app.sync_now().await.unwrap();
    assert_eq!(state_of(&mut anna).await, "held");
    assert_eq!(names(&mut anna).await.len(), 90);

    // Or keep everything here, and go on with the rest.
    let mut change = all_with(10..80, json!({ "is_deleted": true }));
    let items = change["items"].as_array_mut().unwrap();
    items.push(item("new", "p", "New"));
    other.change(change);
    anna.ok("PATCH", "/me/sync", json!({ "action": "keep" }))
        .await;
    app.sync_now().await.unwrap();
    assert_eq!(state_of(&mut anna).await, "on");
    assert_eq!(names(&mut anna).await.len(), 91);
}

#[tokio::test]
async fn keeps_what_is_only_here() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p", "q", "in"]).await;
    app.sync_now().await.unwrap();

    // A subtask that the other app doesn't know, and a task that moved.
    let water = task(&mut anna, "Water").await;
    let own = json!({ "content": "Own", "parent_id": water["id"] });
    anna.ok("POST", "/tasks", own).await;
    let report = task(&mut anna, "Report").await;
    let project = anna
        .ok(
            "POST",
            "/projects",
            json!({ "name": "Mine", "color": "red", "layout": "list" }),
        )
        .await;
    let path = format!("/tasks/{}", report["id"].as_str().unwrap());
    anna.ok("PATCH", &path, json!({ "project_id": project["id"] }))
        .await;
    other
        .change(json!({ "items": [with(item("3", "p", "Water"), json!({ "is_deleted": true }))] }));
    sync(&app, &mut anna).await;
    other.change(
        json!({ "items": [with(item("4", "q", "Report"), json!({ "is_deleted": true }))] }),
    );
    sync(&app, &mut anna).await;
    for name in ["Water", "Own", "Report"] {
        assert!(task(&mut anna, name).await["id"].is_string(), "{name}");
    }

    // Comments don't go to a trash. Those that changed here stay like that.
    let rake = task(&mut anna, "Rake").await;
    let comments = format!("/tasks/{}/comments", rake["id"].as_str().unwrap());
    other.change(json!({ "notes": [{ "id": "n", "item_id": "1", "content": "Big gloves" }] }));
    sync(&app, &mut anna).await;
    let found = anna.ok("GET", &comments, Value::Null).await;
    assert_eq!(found[0]["content"], "Big gloves");
    let path = format!("/comments/{}", found[0]["id"].as_str().unwrap());
    anna.ok("PATCH", &path, json!({ "content": "Mine" })).await;
    other.change(json!({ "notes": [{ "id": "n", "item_id": "1", "content": "Theirs" }] }));
    sync(&app, &mut anna).await;
    other.change(json!({ "notes": [{ "id": "n", "item_id": "1", "is_deleted": true }] }));
    sync(&app, &mut anna).await;
    let found = anna.ok("GET", &comments, Value::Null).await;
    assert_eq!(found[0]["content"], "Mine");

    // What moved out of a task doesn't go along with it.
    other.change(json!({ "items": [
        with(item("1", "p", "Rake"), json!({ "is_deleted": true })),
        with(item("2", "p", "Leaves"), json!({ "child_order": 9 , "parent_id": null })),
    ] }));
    sync(&app, &mut anna).await;
    assert!(task(&mut anna, "Leaves").await["id"].is_string());
    assert_eq!(task(&mut anna, "Rake").await, Value::Null);
}

#[tokio::test]
async fn does_nothing_with_a_strange_answer() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    let before = anna.ok("GET", "/state", Value::Null).await["tasks"].clone();
    // Without most fields, and with things that don't exist.
    for change in [
        json!({ "items": [{ "id": "1" }, { "id": "2" }, { "id": "3" }] }),
        json!({ "items": [{ "id": "1", "content": "" }, { "id": "?", "is_deleted": true }] }),
        json!({ "items": "none" }),
        json!({ "items": [{ "id": 5 }] }),
        json!({ "projects": null }),
        json!({ "projects": [{ "id": "p", "name": "Garden", "is_deleted": true }],
            "items": [with(item("1", "p", "Rake"), json!({ "is_deleted": true }))] }),
    ] {
        other.change(change);
        sync(&app, &mut anna).await;
        let now = anna.ok("GET", "/state", Value::Null).await["tasks"].clone();
        assert_eq!(now, before);
    }
    // The key belongs to someone else.
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();
    other.0.lock().unwrap().account = "other".into();
    other.change(json!({ "items": [with(item("1", "p", "Rake"), json!({ "is_deleted": true }))] }));
    sync(&app, &mut anna).await;
    assert_eq!(state_of(&mut anna).await, "failed");
    let now = anna.ok("GET", "/state", Value::Null).await["tasks"].clone();
    assert_eq!(now, before);
}

/// Anything can happen there, and still nothing gets lost here.
#[tokio::test]
async fn survives_random_changes() {
    // More of them to look for problems that are rare.
    let rounds = std::env::var("SYNC_ROUNDS").map_or(6, |rounds| rounds.parse().unwrap());
    let mut seed = 7u64 + rounds;
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    for _ in 0..rounds {
        let (app, server, other) = with_tasks(60).await;
        let mut anna = server.register("anna", None).await;
        set_up(&mut anna, &["p", "q"]).await;
        app.sync_now().await.unwrap();
        let mut gone = 0;
        for round in 0..25 {
            let items: Vec<_> = (0..1 + random(12))
                .map(|_| {
                    let id = random(70);
                    let mut item = item(
                        &format!("m{id}"),
                        ["p", "q", "x"][random(3) as usize],
                        &format!("Task {id}"),
                    );
                    match random(6) {
                        0 | 1 => item["is_deleted"] = json!(true),
                        2 => item["checked"] = json!(true),
                        3 => item["parent_id"] = json!(format!("m{}", random(70))),
                        4 => item = json!({ "id": item["id"] }),
                        _ => {}
                    }
                    item
                })
                .collect();
            other.change(json!({ "items": items }));
            other.fail((random(5) == 0).then_some(500));
            if state_of(&mut anna).await == "held" {
                break;
            }
            sync(&app, &mut anna).await;
            let status = anna.ok("GET", "/me/sync", Value::Null).await;
            let problem = status["problem"].as_str().unwrap_or_default();
            assert!(!problem.contains("on this server"), "{round}: {problem}");
            // Everything that isn't here anymore is in the trash.
            let trash = anna.ok("GET", "/trash", Value::Null).await;
            let trashed: usize = trash
                .as_array()
                .unwrap()
                .iter()
                .map(|entry| {
                    let tasks = entry["tasks"].as_array().unwrap();
                    tasks
                        .iter()
                        .filter(|task| task["completed_at"].is_null())
                        .count()
                })
                .sum();
            assert!(trashed <= 10, "{trashed}");
            gone = trashed;
        }
        let open = names(&mut anna).await.len();
        assert!(open + gone >= 30, "{open} {gone}");
    }
}

/// Notifications about syncing that are still there.
async fn problems(client: &mut Client<'_>) -> usize {
    let notices = client.ok("GET", "/notices", Value::Null).await;
    let items = notices["items"].as_array().unwrap();
    items.iter().filter(|one| one["kind"] == "sync").count()
}

#[tokio::test]
async fn a_solved_problem_goes_away() {
    let (app, server, other) = start(|_| {}).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, &["p"]).await;
    app.sync_now().await.unwrap();

    // The other app comes back by itself.
    other.fail(Some(500));
    for _ in 0..12 {
        sqlx::query("UPDATE account_syncs SET next_at = 0")
            .execute(&app.db)
            .await
            .unwrap();
        app.sync_now().await.unwrap();
    }
    assert_eq!(problems(&mut anna).await, 1);
    other.fail(None);
    sqlx::query("UPDATE account_syncs SET next_at = 0")
        .execute(&app.db)
        .await
        .unwrap();
    app.sync_now().await.unwrap();
    assert_eq!(problems(&mut anna).await, 0);

    // Or someone stops the sync.
    other.fail(Some(401));
    sync(&app, &mut anna).await;
    assert_eq!(problems(&mut anna).await, 1);
    anna.ok("DELETE", "/me/sync", Value::Null).await;
    assert_eq!(problems(&mut anna).await, 0);
    assert_eq!(anna.state().await["unread"], json!([]));
}
