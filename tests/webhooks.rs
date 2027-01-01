//! Webhooks, sent to a real server that listens on this machine.

mod common;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Router,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use common::{Client, Server, app_with, id, token};
use serde_json::{Value, json};
use wobbo::{App, config::Webhooks};

const NONE: Value = Value::Null;

/// A service that receives events, and answers what it is told to.
#[derive(Clone, Default)]
struct Receiver {
    url: String,
    events: Arc<Mutex<Vec<(HeaderMap, Value)>>>,
    answers: Arc<Mutex<VecDeque<u16>>>,
    /// The answer after those.
    default: Arc<Mutex<Option<u16>>>,
}

impl Receiver {
    async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/hook", listener.local_addr().unwrap());
        let receiver = Self {
            url,
            ..Default::default()
        };
        let router = Router::new()
            .fallback(
                async |State(this): State<Self>, headers: HeaderMap, body: String| {
                    let body = serde_json::from_str(&body).unwrap_or(NONE);
                    this.events.lock().unwrap().push((headers, body));
                    let next = this.answers.lock().unwrap().pop_front();
                    let status = next.or(*this.default.lock().unwrap()).unwrap_or(204);
                    let location = [("location", "/elsewhere")];
                    (StatusCode::from_u16(status).unwrap(), location)
                },
            )
            .with_state(receiver.clone());
        tokio::spawn(async move { axum::serve(listener, router).await });
        receiver
    }

    /// Wait for this many events, and take them.
    #[track_caller]
    fn take(&self, count: usize) -> impl Future<Output = Vec<Value>> {
        let at = std::panic::Location::caller();
        async move {
            for _ in 0..200 {
                if self.events.lock().unwrap().len() >= count {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
            let events = std::mem::take(&mut *self.events.lock().unwrap());
            let events: Vec<_> = events.into_iter().map(|(_, body)| body).collect();
            let types: Vec<_> = events.iter().map(|event| &event["type"]).collect();
            assert_eq!(events.len(), count, "{at}: {types:?}");
            events.iter().for_each(check_format);
            events
        }
    }

    /// Whatever arrived so far, and nothing else will.
    async fn is_quiet(&self) -> bool {
        tokio::time::sleep(Duration::from_millis(250)).await;
        self.events.lock().unwrap().is_empty()
    }
}

/// Compare an event with the spec, refusing fields that it doesn't mention.
fn check_format(event: &Value) {
    fn make_strict(schema: &mut Value) {
        if let Some(fields) = schema.as_object_mut() {
            if fields.contains_key("properties") {
                fields.insert("additionalProperties".into(), json!(false));
            }
            fields.values_mut().for_each(make_strict);
        } else if let Some(items) = schema.as_array_mut() {
            items.iter_mut().for_each(make_strict);
        }
    }
    let mut spec: Value = serde_json::from_str(include_str!("../docs/openapi.json")).unwrap();
    make_strict(&mut spec["components"]["schemas"]);
    let name = event["type"].as_str().unwrap();
    assert!(spec["webhooks"][name].is_object(), "{name} isn't described");
    let schema = json!({ "$ref": "#/components/schemas/Event", "components": spec["components"] });
    let validator = jsonschema::options()
        .should_validate_formats(true)
        .build(&schema)
        .unwrap();
    let errors: Vec<_> = validator
        .iter_errors(event)
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?} in {event}");
}

async fn start(webhooks: Webhooks) -> (App, Server) {
    let app = app_with(|config| config.webhooks = webhooks).await;
    tokio::spawn(app.clone().send_webhooks());
    (app.clone(), Server(app.router()))
}

const ALL: [&str; 7] = [
    "task.added",
    "task.changed",
    "task.completed",
    "task.reopened",
    "task.deleted",
    "task.assigned",
    "comment.added",
];

async fn hook(client: &mut Client<'_>, to: &Receiver, projects: Value) -> String {
    let body = json!({ "name": "Test", "url": to.url, "events": ALL, "project_ids": projects });
    id(&client.ok("POST", "/me/webhooks", body).await)
}

async fn show(client: &mut Client<'_>, id: &str) -> Value {
    let list = client.ok("GET", "/me/webhooks", NONE).await;
    let list = list["webhooks"].as_array().unwrap();
    list.iter().find(|w| w["id"] == id).unwrap().clone()
}

fn types(events: &[Value]) -> Vec<&str> {
    events.iter().map(|e| e["type"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn tells_what_changes() {
    let (_app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let before = anna.task(json!({ "content": "Before" })).await;
    let receiver = Receiver::start().await;
    hook(&mut anna, &receiver, NONE).await;

    let task = json!({ "content": "Sweep", "project_id": project, "labels": ["b", "a"], "due_date": "2030-01-01", "recurrence": "FREQ=DAILY" });
    let task = anna.task(task).await;
    let [event] = &receiver.take(1).await[..] else {
        panic!()
    };
    assert_eq!(event["type"], "task.added");
    assert_eq!(event["task"]["labels"], json!(["a", "b"]));
    assert_eq!(event["project"], json!({ "id": project, "name": "Home" }));
    assert_eq!(event["user"]["name"], "anna");

    let path = format!("/tasks/{task}");
    // Says what changed, also for labels.
    let change = json!({ "content": "Mop", "labels": ["b", "c"] });
    anna.ok("PATCH", &path, change).await;
    let events = receiver.take(1).await;
    assert_eq!(events[0]["type"], "task.changed");
    let expected = json!({ "content": { "from": "Sweep", "to": "Mop" }, "labels": { "from": ["a", "b"], "to": ["b", "c"] } });
    assert_eq!(events[0]["changes"], expected);
    // Nothing really changed.
    anna.ok("PATCH", &path, json!({ "content": "Mop" })).await;
    anna.ok("POST", "/tasks/reorder", json!({ "ids": [before, task] }))
        .await;
    assert!(receiver.is_quiet().await);

    // A task that repeats moves on.
    let today = json!({ "today": "2030-01-01" });
    anna.ok("POST", &format!("{path}/complete"), today.clone())
        .await;
    let events = receiver.take(1).await;
    assert_eq!(events[0]["type"], "task.completed");
    let moved = json!({ "from": "2030-01-01", "to": "2030-01-02" });
    assert_eq!(events[0]["changes"], json!({ "due_date": moved }));
    anna.ok("POST", &format!("{path}/reopen?due_date=2030-01-01"), NONE)
        .await;
    assert_eq!(receiver.take(1).await[0]["type"], "task.reopened");

    // With a subtask, which is part of what happens to the task.
    anna.ok("PATCH", &path, json!({ "recurrence": null })).await;
    let sub = json!({ "content": "Bucket", "parent_id": task });
    anna.task(sub).await;
    anna.ok(
        "POST",
        &format!("{path}/comments"),
        json!({ "content": "Hi" }),
    )
    .await;
    let events = receiver.take(3).await;
    assert_eq!(
        types(&events),
        ["task.changed", "task.added", "comment.added"]
    );
    assert_eq!(events[2]["comment"]["content"], "Hi");
    assert_eq!(events[2]["comment"]["user_name"], "anna");
    assert_eq!(events[2]["task"]["comment_count"], 1);
    anna.ok("POST", &format!("{path}/complete"), today).await;
    assert_eq!(types(&receiver.take(2).await), ["task.completed"; 2]);
    anna.ok("POST", &format!("{path}/reopen"), NONE).await;
    assert_eq!(types(&receiver.take(2).await), ["task.reopened"; 2]);

    // To the trash and back, with everything it had.
    anna.ok("DELETE", &path, NONE).await;
    let events = receiver.take(2).await;
    assert_eq!(types(&events), ["task.deleted"; 2]);
    let deleted = events.iter().find(|e| e["task"]["id"] == *task).unwrap();
    assert_eq!(deleted["task"]["labels"], json!(["b", "c"]));
    assert_eq!(deleted["task"]["comment_count"], 1);
    anna.ok("POST", &format!("{path}/restore"), NONE).await;
    assert_eq!(types(&receiver.take(2).await), ["task.added"; 2]);

    // Requests that say the same again are not another event.
    let twice = json!({ "id": "0197d3b0-0000-7000-8000-000000000001", "content": "Once" });
    anna.task(twice.clone()).await;
    anna.task(twice).await;
    receiver.take(1).await;
    assert!(receiver.is_quiet().await);

    // The public API counts too.
    let key = json!({ "name": "Key", "access": "write" });
    let key = token(&anna.ok("POST", "/me/keys", key).await);
    let request = axum::http::Request::post("/api/v1/tasks")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(r#"{"title": "By key"}"#))
        .unwrap();
    let response = tower::ServiceExt::oneshot(server.0.clone(), request).await;
    assert_eq!(response.unwrap().status(), 201);
    let events = receiver.take(1).await;
    assert_eq!(events[0]["task"]["content"], "By key");
    assert_eq!(events[0]["user"]["name"], "anna");
}

#[tokio::test]
async fn only_includes_what_the_owner_sees() {
    let (_app, server) = start(Webhooks::Everyone).await;
    let mut anna = server.register("anna", None).await;
    let shared = anna.project("Shared").await;
    let private = anna.project("Private").await;
    let invite = anna
        .call("POST", &format!("/projects/{shared}/invites"), NONE)
        .await
        .1;
    let mut ben = server
        .register("ben", Some(invite["token"].as_str().unwrap()))
        .await;
    let ben_id = ben.state().await["user"]["id"].as_str().unwrap().to_owned();
    assert_eq!(ben.state().await["projects"].as_array().unwrap().len(), 2);

    let receiver = Receiver::start().await;
    let webhook = hook(&mut ben, &receiver, NONE).await;
    // He can't pick projects of others, or see webhooks of others.
    let body = json!({ "name": "x", "url": receiver.url, "events": ALL, "project_ids": [private] });
    ben.err("POST", "/me/webhooks", body, 404).await;
    let path = format!("/me/webhooks/{webhook}");
    anna.err("PATCH", &path, json!({ "enabled": false }), 404)
        .await;
    anna.err("GET", &format!("{path}/deliveries"), NONE, 404)
        .await;
    anna.err("POST", &format!("{path}/secret"), NONE, 404).await;
    anna.err("POST", &format!("{path}/test"), NONE, 404).await;

    anna.task(json!({ "content": "Secret", "project_id": private }))
        .await;
    anna.task(json!({ "content": "Secret" })).await;
    let task = json!({ "content": "Open", "project_id": shared, "assignee_id": ben_id });
    let task = anna.task(task).await;
    let events = receiver.take(2).await;
    assert_eq!(types(&events), ["task.added", "task.assigned"]);
    assert_eq!(events[0]["user"]["name"], "anna");
    assert!(!events[0].to_string().contains("example.com"));

    // To where he can't see it, and back.
    let path = format!("/tasks/{task}");
    let away = json!({ "project_id": private, "content": "Hidden", "assignee_id": null });
    anna.ok("PATCH", &path, away).await;
    let events = receiver.take(1).await;
    assert_eq!(events[0]["type"], "task.deleted");
    assert_eq!(events[0]["task"]["content"], "Open");
    assert_eq!(events[0]["project"]["name"], "Shared");
    anna.ok("PATCH", &path, json!({ "project_id": shared }))
        .await;
    let events = receiver.take(1).await;
    assert_eq!(types(&events), ["task.added"]);

    // Something waits while his access ends.
    *receiver.default.lock().unwrap() = Some(503);
    anna.ok("PATCH", &path, json!({ "content": "Too late" }))
        .await;
    receiver.take(1).await;
    anna.ok(
        "DELETE",
        &format!("/projects/{shared}/members/{ben_id}"),
        NONE,
    )
    .await;
    anna.ok("PATCH", &path, json!({ "content": "Gone" })).await;
    let hook = format!("/me/webhooks/{webhook}");
    ben.ok("PATCH", &hook, json!({ "enabled": true })).await;
    assert!(receiver.is_quiet().await);
    let log = ben.ok("GET", &format!("{hook}/deliveries"), NONE).await;
    assert_eq!(
        log[0]["error"],
        "Not sent, the project isn't included anymore"
    );

    // A disabled account gets nothing.
    *receiver.default.lock().unwrap() = None;
    ben.task(json!({ "content": "Mine" })).await;
    receiver.take(1).await;
    let mut other = server.app_user(&mut anna, "cleo").await;
    let cleo = other.state().await["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let theirs = Receiver::start().await;
    self::hook(&mut other, &theirs, NONE).await;
    let project = other.project("Team").await;
    let invite = other
        .ok("POST", &format!("/projects/{project}/invites"), NONE)
        .await;
    let accept = format!("/invites/{}/accept", token(&invite));
    anna.ok("POST", &accept, NONE).await;
    anna.task(json!({ "content": "One", "project_id": project }))
        .await;
    theirs.take(1).await;
    let user = format!("/admin/users/{cleo}");
    anna.ok("PATCH", &user, json!({ "disabled": true })).await;
    anna.task(json!({ "content": "Two", "project_id": project }))
        .await;
    assert!(theirs.is_quiet().await);
}

#[tokio::test]
async fn only_sends_chosen_events_and_projects() {
    let (_app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let home = anna.project("Home").await;
    let receiver = Receiver::start().await;
    let webhook = hook(&mut anna, &receiver, json!([home])).await;
    let path = format!("/me/webhooks/{webhook}");
    let events = json!({ "events": ["task.completed"] });
    anna.ok("PATCH", &path, events).await;
    let other = anna.task(json!({ "content": "Other" })).await;
    let task = anna
        .task(json!({ "content": "Mine", "project_id": home }))
        .await;
    for id in [&other, &task] {
        let today = json!({ "today": "2030-01-01" });
        anna.ok("POST", &format!("/tasks/{id}/complete"), today)
            .await;
    }
    let events = receiver.take(1).await;
    assert_eq!(events[0]["task"]["id"], *task);

    let bad = [
        json!({ "events": [] }),
        json!({ "events": ["task.exploded"] }),
        json!({ "project_ids": [] }),
        json!({ "url": "file:///etc/passwd" }),
        json!({ "url": "http://169.254.169.254/latest/meta-data" }),
        json!({ "name": " " }),
    ];
    for body in bad {
        anna.err("PATCH", &path, body, 400).await;
    }
    // Off, then nothing is kept for later either.
    anna.ok("PATCH", &path, json!({ "enabled": false, "events": ALL }))
        .await;
    anna.task(json!({ "content": "Quiet", "project_id": home }))
        .await;
    anna.ok("PATCH", &path, json!({ "enabled": true })).await;
    assert!(receiver.is_quiet().await);
    anna.ok("DELETE", &path, NONE).await;
    anna.task(json!({ "content": "Quiet", "project_id": home }))
        .await;
    assert!(receiver.is_quiet().await);
}

#[tokio::test]
async fn summarizes_large_changes() {
    let (_app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let receiver = Receiver::start().await;
    hook(&mut anna, &receiver, NONE).await;
    let import = |id: u8, count: usize| {
        let tasks: Vec<_> = (0..count)
            .map(|n| json!({ "task": { "content": format!("Task {n}"), "labels": ["x"] }, "comments": [] }))
            .collect();
        json!({ "projects": [{ "id": format!("0197d3b0-0000-7000-8000-0000000000{id:02}"), "inbox": false, "name": "Large", "color": "red", "layout": "list", "archived": false, "sections": [], "tasks": tasks }] })
    };
    anna.ok("POST", "/import", import(10, 3)).await;
    assert_eq!(types(&receiver.take(3).await), ["task.added"; 3]);
    anna.ok("POST", "/import", import(11, 500)).await;
    let events = receiver.take(1).await;
    assert_eq!(events[0]["type"], "project.changed");
    assert_eq!(events[0]["task_count"], 500);
    assert_eq!(events[0]["project"]["name"], "Large");
    assert!(receiver.is_quiet().await);

    // Who only sees where one of them came from still hears that it left.
    let known = |key: &str, name: &str, sources: Vec<String>| {
        let tasks: Vec<_> = (sources.iter())
            .map(
                |source| json!({ "task": { "content": source }, "source": source, "comments": [] }),
            )
            .collect();
        json!({ "id": uuid::Uuid::new_v4().to_string(), "key": key, "inbox": false, "name": name, "color": "red", "layout": "list", "archived": false, "sections": [], "tasks": tasks })
    };
    let away = || "account-away".to_owned();
    let first = [
        known("csv:a", "Home", vec![away()]),
        known("csv:b", "Shed", vec!["account-first".into()]),
    ];
    anna.ok("POST", "/import", json!({ "projects": first }))
        .await;
    let state = anna.state().await;
    let projects = state["projects"].as_array().unwrap();
    let home = id(projects.iter().find(|p| p["name"] == "Home").unwrap());
    let other = Receiver::start().await;
    hook(&mut anna, &other, json!([home])).await;
    let many = (0..200)
        .map(|n| format!("account-more-{n}"))
        .chain([away()])
        .collect();
    let moved = json!({ "projects": [known("csv:b", "Shed", many)], "update": true });
    anna.ok("POST", "/import", moved).await;
    assert_eq!(types(&other.take(1).await), ["task.deleted"]);
    assert!(other.is_quiet().await);
}

#[tokio::test]
async fn keeps_trying_in_order() {
    let (app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let receiver = Receiver::start().await;
    let webhook = hook(&mut anna, &receiver, NONE).await;
    let path = format!("/me/webhooks/{webhook}");
    receiver.answers.lock().unwrap().push_back(500);
    for name in ["One", "Two", "Three"] {
        anna.task(json!({ "content": name })).await;
    }
    let first = receiver.take(1).await;
    assert_eq!(first[0]["task"]["content"], "One");
    // The others wait for the first.
    assert!(receiver.is_quiet().await);
    let state = show(&mut anna, &webhook).await;
    assert_eq!(state["waiting"], 3);
    let log = anna.ok("GET", &format!("{path}/deliveries"), NONE).await;
    assert_eq!(log[2]["error"], "Answered with status 500");
    assert_eq!(log[2]["attempts"], 1);
    assert_eq!(log[2]["finished_at"], NONE);

    // Still there after a restart, which is where another worker takes over.
    app.shutdown.cancel();
    let waiting = log[2]["id"].as_str().unwrap();
    anna.ok("POST", &format!("{path}/deliveries/{waiting}/resend"), NONE)
        .await;
    let mut restarted = app.clone();
    restarted.shutdown = Default::default();
    tokio::time::sleep(Duration::from_millis(50)).await;
    tokio::spawn(restarted.send_webhooks());
    let events = receiver.take(3).await;
    assert_eq!(events[0]["id"], first[0]["id"]);
    let names: Vec<_> = events.iter().map(|e| &e["task"]["content"]).collect();
    assert_eq!(names, ["One", "Two", "Three"]);

    // Once more, as the same event.
    tokio::time::sleep(Duration::from_millis(100)).await;
    anna.ok("POST", &format!("{path}/deliveries/{waiting}/resend"), NONE)
        .await;
    assert_eq!(receiver.take(1).await[0]["id"], first[0]["id"]);
}

#[tokio::test]
async fn turns_off_when_it_keeps_failing() {
    let (app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let receiver = Receiver::start().await;
    let webhook = hook(&mut anna, &receiver, NONE).await;
    let path = format!("/me/webhooks/{webhook}");
    let task = anna.task(json!({ "content": "0" })).await;
    receiver.take(1).await;

    // Refused ones don't hold up the rest, but too many in a row do.
    *receiver.default.lock().unwrap() = Some(404);
    for n in 1..=22 {
        anna.ok(
            "PATCH",
            &format!("/tasks/{task}"),
            json!({ "content": n.to_string() }),
        )
        .await;
    }
    for _ in 0..100 {
        if show(&mut anna, &webhook).await["enabled"] == false {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let state = show(&mut anna, &webhook).await;
    assert_eq!(state["enabled"], false);
    // Administrators hear about it, unless nobody can turn it on again.
    let stopped = async |anna: &mut Client<'_>| {
        app.check_problems().await.unwrap();
        let problems = anna.state().await["server"]["problems"].clone();
        problems
            .as_array()
            .unwrap()
            .iter()
            .any(|problem| problem["name"] == "webhooks")
    };
    assert!(stopped(&mut anna).await);
    anna.ok("PATCH", "/admin/options", json!({ "webhooks": "off" }))
        .await;
    assert!(!stopped(&mut anna).await);
    anna.ok("PATCH", &path, json!({ "enabled": false })).await;
    anna.err("PATCH", &path, json!({ "enabled": true }), 403)
        .await;
    anna.ok("PATCH", "/admin/options", json!({ "webhooks": "admins" }))
        .await;
    let problem = state["problem"].as_str().unwrap();
    assert!(
        problem.contains("20 events") && problem.contains("404"),
        "{problem}"
    );
    let received = receiver.events.lock().unwrap().len();
    assert!((20..=21).contains(&received), "{received}");
    receiver.events.lock().unwrap().clear();

    // What waited is sent once it is on again.
    *receiver.default.lock().unwrap() = Some(503);
    anna.ok("PATCH", &path, json!({ "enabled": true })).await;
    assert_eq!(show(&mut anna, &webhook).await["problem"], NONE);
    anna.ok(
        "PATCH",
        &format!("/tasks/{task}"),
        json!({ "content": "x" }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    // The last attempt of a day.
    sqlx::query(
        "UPDATE webhook_deliveries SET attempts = 9, next_at = 0 WHERE finished_at IS NULL",
    )
    .execute(&app.db)
    .await
    .unwrap();
    // Wake it up.
    anna.ok(
        "PATCH",
        &format!("/tasks/{task}"),
        json!({ "content": "y" }),
    )
    .await;
    for _ in 0..100 {
        if show(&mut anna, &webhook).await["enabled"] == false {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let state = show(&mut anna, &webhook).await;
    assert_eq!(
        state["problem"],
        "Turned off after trying for a day. Answered with status 503."
    );

    // The other side can ask to stop.
    *receiver.default.lock().unwrap() = Some(410);
    anna.ok("PATCH", &path, json!({ "enabled": true })).await;
    anna.ok(
        "PATCH",
        &format!("/tasks/{task}"),
        json!({ "content": "z" }),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(show(&mut anna, &webhook).await["enabled"], false);
}

#[tokio::test]
async fn limits_what_waits_and_what_is_kept() {
    // Nothing is sent here.
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let receiver = Receiver::start().await;
    let webhook = hook(&mut anna, &receiver, NONE).await;
    let task = anna.task(json!({ "content": "One" })).await;
    let fill = "INSERT INTO webhook_deliveries (id, webhook_id, event_id, event, payload, created_at, attempts, next_at)
        SELECT id || '-' || $1, webhook_id, event_id, event, payload, created_at, attempts, next_at
        FROM webhook_deliveries WHERE id NOT LIKE '%-_____'";
    for n in 10_001..11_000 {
        sqlx::query(fill)
            .bind(n.to_string())
            .execute(&app.db)
            .await
            .unwrap();
    }
    assert_eq!(show(&mut anna, &webhook).await["waiting"], 1000);
    anna.ok(
        "PATCH",
        &format!("/tasks/{task}"),
        json!({ "content": "Two" }),
    )
    .await;
    let state = show(&mut anna, &webhook).await;
    assert_eq!(
        (&state["waiting"], &state["enabled"]),
        (&json!(1000), &json!(false))
    );
    assert!(state["problem"].as_str().unwrap().contains("1000 events"));
    // The change itself went fine, and nothing is left behind.
    assert_eq!(anna.find(&task).await.unwrap()["content"], "Two");
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task_changes")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn signs_and_tests() {
    let (_app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let receiver = Receiver::start().await;
    let body = json!({ "name": "Test", "url": receiver.url, "events": ALL, "enabled": false });
    let created = anna.ok("POST", "/me/webhooks", body).await;
    let secret = created["secret"].as_str().unwrap();
    assert!(secret.starts_with("whsec_"));
    let path = format!("/me/webhooks/{}", id(&created));
    assert!(
        !anna
            .ok("GET", "/me/webhooks", NONE)
            .await
            .to_string()
            .contains("whsec_")
    );

    let result = anna.ok("POST", &format!("{path}/test"), NONE).await;
    assert_eq!(result["error"], NONE);
    let headers = receiver.events.lock().unwrap()[0].0.clone();
    let events = receiver.take(1).await;
    assert_eq!(events[0]["type"], "webhook.test");
    assert_eq!(headers["webhook-id"], events[0]["id"].as_str().unwrap());
    assert!(
        headers["webhook-signature"]
            .to_str()
            .unwrap()
            .starts_with("v1,")
    );
    assert_eq!(headers["content-type"], "application/json");

    // Redirects could lead anywhere.
    receiver.answers.lock().unwrap().push_back(302);
    let result = anna.ok("POST", &format!("{path}/test"), NONE).await;
    let expected = "Answered with status 302, redirects are not followed";
    assert_eq!(result["error"], expected);
    receiver.take(1).await;
    let log = anna.ok("GET", &format!("{path}/deliveries"), NONE).await;
    assert_eq!(log.as_array().unwrap().len(), 2);
    assert_eq!(log[0]["error"], expected);

    let renewed = anna.ok("POST", &format!("{path}/secret"), NONE).await;
    assert_ne!(renewed["secret"], secret);

    // Gone along with keys.
    let body =
        json!({ "current": "correct horse", "password": "staple battery 9", "revoke_keys": true });
    anna.ok("POST", "/me/password", body).await;
    let list = anna.ok("GET", "/me/webhooks", NONE).await;
    assert_eq!(list["webhooks"], json!([]));
}

#[tokio::test]
async fn protects_the_network_of_the_server() {
    let (_app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    let mut ben = server.app_user(&mut anna, "ben").await;
    let receiver = Receiver::start().await;
    let body = |url: &str| json!({ "name": "x", "url": url, "events": ALL });
    let named = receiver.url.replace("127.0.0.1", "localhost");
    assert_eq!(ben.ok("GET", "/me/webhooks", NONE).await["local"], false);
    ben.err("POST", "/me/webhooks", body(&receiver.url), 400)
        .await;
    // A name can lead to such an address too, which shows when connecting.
    let hook = id(&ben.ok("POST", "/me/webhooks", body(&named)).await);
    let result = ben
        .ok("POST", &format!("/me/webhooks/{hook}/test"), NONE)
        .await;
    assert_eq!(result["error"], "This address can't be used on this server");
    ben.task(json!({ "content": "Knock" })).await;
    assert!(receiver.is_quiet().await);

    // Fine for administrators, until they aren't anymore.
    let mut cleo = server.app_user(&mut anna, "cleo").await;
    let cleo_id = cleo.state().await["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let user = format!("/admin/users/{cleo_id}");
    anna.ok("PATCH", &user, json!({ "is_admin": true })).await;
    let hook = id(&cleo.ok("POST", "/me/webhooks", body(&receiver.url)).await);
    cleo.task(json!({ "content": "One" })).await;
    receiver.take(1).await;
    anna.ok("PATCH", &user, json!({ "is_admin": false })).await;
    cleo.task(json!({ "content": "Two" })).await;
    assert!(receiver.is_quiet().await);
    let log = cleo
        .ok("GET", &format!("/me/webhooks/{hook}/deliveries"), NONE)
        .await;
    assert_eq!(log[0]["error"], "This address can't be used on this server");

    // Nobody, or not at all.
    for (setting, status) in [(Webhooks::Public, 400), (Webhooks::Off, 403)] {
        let (_app, server) = start(setting).await;
        let mut admin = server.register("anna", None).await;
        admin
            .err("POST", "/me/webhooks", body(&receiver.url), status)
            .await;
        let list = admin.ok("GET", "/me/webhooks", NONE).await;
        assert_eq!(list["allowed"], setting != Webhooks::Off);
    }
}

#[tokio::test]
async fn slow_services_do_not_slow_the_app() {
    let (_app, server) = start(Webhooks::Admins).await;
    let mut anna = server.register("anna", None).await;
    // Accepts connections, and then says nothing.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    for _ in 0..5 {
        let body = json!({ "name": "Slow", "url": url, "events": ALL });
        anna.ok("POST", "/me/webhooks", body).await;
    }
    let began = std::time::Instant::now();
    for n in 0..30 {
        anna.task(json!({ "content": format!("{n}") })).await;
    }
    assert!(
        began.elapsed() < Duration::from_secs(8),
        "{:?}",
        began.elapsed()
    );
}

impl Server {
    /// Someone with an account of their own.
    async fn app_user(&self, admin: &mut Client<'_>, name: &str) -> Client<'_> {
        let invite = admin.ok("POST", "/invites", NONE).await;
        self.register(name, Some(&token(&invite))).await
    }
}

/// Columns that are stored differently from how the app sees them.
#[tokio::test]
async fn includes_turns_and_waiting() {
    let (_app, server) = start(Webhooks::Admins).await;
    let receiver = Receiver::start().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let invite = anna
        .ok("POST", &format!("/projects/{project}/invites"), NONE)
        .await;
    let invite = token(&invite);
    let mut bob = server.register("bob", Some(&invite)).await;
    bob.call("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;
    let a = id(&anna.state().await["user"]);
    let b = id(&bob.state().await["user"]);
    let task = anna
        .task(json!({ "content": "Dishes", "project_id": project, "due_date": "2027-01-05", "wait_until": "2027-01-04",
            "recurrence": "FREQ=DAILY", "turns": [a, b] }))
        .await;
    hook(&mut anna, &receiver, json!([project])).await;
    anna.ok(
        "POST",
        &format!("/tasks/{task}/complete"),
        json!({ "today": "2027-01-05", "due_date": "2027-01-05" }),
    )
    .await;
    let events = receiver.take(2).await;
    let done = events.iter().find(|e| e["type"] == "task.completed");
    let done = &done.expect("completed")["task"];
    assert_eq!(done["assignee_id"], json!(b));
    assert_eq!(done["turns"], json!([a, b]));
    assert_eq!(done["wait_until"], "2027-01-05");
    assert!(done["last_completed_at"].is_string());
}

#[tokio::test]
async fn tells_what_guests_do() {
    let (_app, server) = start(Webhooks::Admins).await;
    let receiver = Receiver::start().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let plants = json!({ "content": "Plants", "project_id": project, "due_date": "2027-01-05", "recurrence": "FREQ=DAILY" });
    let plants = anna.task(plants).await;
    let can = json!({ "name": "Sitter", "view": true, "add": true, "complete": true });
    let link = anna
        .ok("POST", &format!("/projects/{project}/links"), can)
        .await;
    let path = format!("/shared/{}", token(&link));
    hook(&mut anna, &receiver, json!([project])).await;
    let mut guest = server.client();
    let due = json!({ "due_date": "2027-01-05" });
    let url = format!("{path}/tasks/{plants}/complete");
    guest.ok("POST", &url, due).await;
    let task = json!({ "content": "Buy soil", "guest_name": "Sam" });
    guest.ok("POST", &format!("{path}/tasks"), task).await;
    let events = receiver.take(2).await;
    assert_eq!(types(&events), ["task.completed", "task.added"]);
    assert_eq!(events[0]["user"], NONE);
}
