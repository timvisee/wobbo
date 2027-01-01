//! Syncing between real Wobbo servers, that talk to each other over HTTP.

mod common;

use std::time::Duration;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use axum::{
    extract::{Request, State},
    http::StatusCode,
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response},
};
use common::{Client, Server, app_with, id, token};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wobbo::App;

struct Place {
    app: App,
    server: Server,
    url: String,
    /// Do what is asked, but lose the answer.
    lose: Arc<AtomicBool>,
}

async fn lossy(State(lose): State<Arc<AtomicBool>>, request: Request, next: Next) -> Response {
    let is_change = request.method() == "POST";
    let response = next.run(request).await;
    if is_change && lose.swap(false, Ordering::SeqCst) {
        return (StatusCode::BAD_GATEWAY, "lost").into_response();
    }
    response
}

async fn place() -> Place {
    place_with(|_| {}).await
}

async fn place_with(change: impl FnOnce(&mut wobbo::config::Config)) -> Place {
    let app = app_with(change).await;
    let lose = Arc::new(AtomicBool::new(false));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = app.clone().router();
    let served = router
        .clone()
        .layer(from_fn_with_state(lose.clone(), lossy));
    tokio::spawn(async move { axum::serve(listener, served).await.unwrap() });
    Place {
        app,
        server: Server(router),
        url,
        lose,
    }
}

async fn key(client: &mut Client<'_>, access: &str, projects: Value) -> String {
    let input = json!({ "name": "Sync", "access": access, "project_ids": projects });
    token(&client.ok("POST", "/me/keys", input).await)
}

/// What to choose for everything, with some of it changed.
fn all(there: &Place, token: &str, projects: &[&str], more: Value) -> Value {
    let mut input = json!({ "address": there.url, "token": token, "projects": projects,
        "new_projects": true, "deletes": true, "direction": "both", "deletes_there": true });
    for (name, value) in more.as_object().unwrap() {
        input[name] = value.clone();
    }
    input
}

async fn settle(app: &App) {
    for _ in 0..4 {
        for sql in [
            "UPDATE sync_queue SET at = 0",
            "UPDATE account_syncs SET next_at = 0",
        ] {
            sqlx::query(sql).execute(&app.db).await.unwrap();
        }
        app.sync_now().await.unwrap();
    }
}

async fn open(client: &mut Client<'_>) -> Vec<Value> {
    let state = client.state().await;
    let tasks = state["tasks"].as_array().unwrap().iter();
    let open = tasks.filter(|task| task["completed_at"].is_null());
    open.cloned().collect()
}

async fn names(client: &mut Client<'_>) -> Vec<String> {
    let tasks = open(client).await;
    let names = tasks.iter().map(|task| task["content"].as_str().unwrap());
    let mut names: Vec<_> = names.map(str::to_owned).collect();
    names.sort();
    names
}

async fn sync_of(client: &mut Client<'_>) -> Value {
    client.ok("GET", "/me/sync", Value::Null).await
}

/// Add someone who has an account already.
async fn share(owner: &mut Client<'_>, project: &str, name: &str) {
    let path = format!("/projects/{project}/members");
    let email = json!({ "email": format!("{name}@example.com") });
    owner.ok("POST", &path, email).await;
}

#[tokio::test]
async fn keeps_two_servers_the_same() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    let path = format!("/projects/{garden}/sections");
    let section = id(&other.ok("POST", &path, json!({ "name": "Later" })).await);
    let new = json!({ "content": "Mow", "project_id": garden, "section_id": section,
        "priority": 2, "labels": ["outside"], "description": "All of it",
        "due_date": "2027-03-01", "due_time": "09:30", "recurrence": "FREQ=WEEKLY;FLEX=1" });
    let mow = other.task(new).await;
    let edges = json!({ "content": "Edges", "parent_id": mow });
    let edges = other.task(edges).await;
    let path = format!("/tasks/{mow}/comments");
    other
        .ok("POST", &path, json!({ "content": "With care" }))
        .await;

    // Look first.
    let read = key(&mut other, "read", Value::Null).await;
    let token = key(&mut other, "write", Value::Null).await;
    let look = json!({ "address": home.url, "token": token });
    anna.err("POST", "/me/sync/look", look, 400).await;
    let look = json!({ "address": work.url, "token": token });
    let found = anna.ok("POST", "/me/sync/look", look).await;
    assert_eq!(found["account"], "other@example.com");
    assert_eq!(found["can_write"], true);
    let project = &found["projects"][1];
    assert_eq!(
        (&project["name"], &project["tasks"]),
        (&json!("Garden"), &json!(2))
    );
    // One that can only read.
    let input = all(&work, &read, &[&garden], json!({}));
    anna.err("PUT", "/me/sync", input, 400).await;
    let input = all(&work, &token, &[&garden], json!({}));
    anna.ok("PUT", "/me/sync", input).await;
    settle(&home.app).await;

    // Everything is the same, also the IDs.
    let here = anna.find(&mow).await.unwrap();
    let there = other.find(&mow).await.unwrap();
    for field in [
        "content",
        "project_id",
        "section_id",
        "priority",
        "labels",
        "description",
        "due_date",
        "due_time",
        "recurrence",
        "created_at",
        "comment_count",
    ] {
        assert_eq!(here[field], there[field], "{field}");
    }
    assert_eq!(anna.find(&edges).await.unwrap()["parent_id"], mow.as_str());

    // New here, and changes on both sides.
    let seeds = json!({ "content": "Seeds", "project_id": garden, "recurrence": "FREQ=DAILY",
        "due_date": "2027-03-01" });
    let seeds = anna.task(seeds).await;
    let path = format!("/tasks/{seeds}/comments");
    anna.ok("POST", &path, json!({ "content": "Many" })).await;
    anna.ok("PATCH", &format!("/tasks/{mow}"), json!({ "priority": 1 }))
        .await;
    other
        .ok(
            "PATCH",
            &format!("/tasks/{mow}"),
            json!({ "content": "Mow it" }),
        )
        .await;
    settle(&home.app).await;
    let there = other.find(&seeds).await.unwrap();
    assert_eq!(
        (&there["recurrence"], &there["comment_count"]),
        (&json!("FREQ=DAILY"), &json!(1))
    );
    for client in [&mut anna, &mut other] {
        let task = client.find(&mow).await.unwrap();
        assert_eq!(
            (&task["content"], &task["priority"]),
            (&json!("Mow it"), &json!(1))
        );
    }

    // One that repeats moves on and counts, on both sides.
    let today = json!({ "today": "2027-03-01" });
    anna.ok("POST", &format!("/tasks/{seeds}/complete"), today.clone())
        .await;
    other
        .ok("POST", &format!("/tasks/{mow}/complete"), today.clone())
        .await;
    settle(&home.app).await;
    for client in [&mut anna, &mut other] {
        for id in [&seeds, &mow] {
            let task = client.find(id).await.unwrap();
            assert_ne!(task["due_date"], "2027-03-01");
            assert!(task["last_done_at"].is_i64());
        }
    }

    // Completing, reopening and deleting.
    anna.ok("POST", &format!("/tasks/{edges}/complete"), today)
        .await;
    settle(&home.app).await;
    assert!(other.find(&edges).await.unwrap()["completed_at"].is_i64());
    other
        .ok("POST", &format!("/tasks/{edges}/reopen"), json!({}))
        .await;
    settle(&home.app).await;
    assert!(anna.find(&edges).await.unwrap()["completed_at"].is_null());
    other
        .ok("DELETE", &format!("/tasks/{edges}"), Value::Null)
        .await;
    settle(&home.app).await;
    assert!(anna.find(&edges).await.is_none());
    let trash = anna.ok("GET", "/trash", Value::Null).await;
    assert!(trash.to_string().contains("Edges"), "{trash}");
    anna.ok("DELETE", &format!("/tasks/{seeds}"), Value::Null)
        .await;
    settle(&home.app).await;
    // There is time to undo it first.
    assert!(other.find(&seeds).await.is_some());
    sqlx::query("UPDATE deleted_tasks SET deleted_at = deleted_at - 700000")
        .execute(&home.app.db)
        .await
        .unwrap();
    settle(&home.app).await;
    assert!(other.find(&seeds).await.is_none());
    assert_eq!(sync_of(&mut anna).await["state"], "on");

    // Restored, on both sides.
    anna.ok("POST", &format!("/tasks/{seeds}/restore"), Value::Null)
        .await;
    other
        .ok("POST", &format!("/tasks/{edges}/restore"), Value::Null)
        .await;
    settle(&home.app).await;
    assert_eq!(names(&mut anna).await, ["Edges", "Mow it", "Seeds"]);
    assert_eq!(names(&mut other).await, ["Edges", "Mow it", "Seeds"]);
}

#[tokio::test]
async fn deletes_only_what_someone_deleted() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    let shed = other.project("Shed").await;
    for index in 0..12 {
        let project = if index < 6 { &garden } else { &shed };
        other
            .task(json!({ "content": format!("T{index}"), "project_id": project }))
            .await;
    }
    let token = key(&mut other, "write", Value::Null).await;
    let input = all(&work, &token, &[&garden, &shed], json!({}));
    anna.ok("PUT", "/me/sync", input).await;
    settle(&home.app).await;
    assert_eq!(open(&mut anna).await.len(), 12);

    // A whole project, or all tasks for a reason that nobody knows.
    other
        .ok("DELETE", &format!("/projects/{shed}"), Value::Null)
        .await;
    settle(&home.app).await;
    assert_eq!(open(&mut anna).await.len(), 12);
    sqlx::query("DELETE FROM tasks")
        .execute(&work.app.db)
        .await
        .unwrap();
    settle(&home.app).await;
    assert_eq!(open(&mut anna).await.len(), 12);
    // Also when it starts from nothing.
    sqlx::query("UPDATE account_syncs SET cursor = '1.a.b', reload = 1")
        .execute(&home.app.db)
        .await
        .unwrap();
    settle(&home.app).await;
    assert_eq!(open(&mut anna).await.len(), 12);
    // It isn't there anymore, so changing it does nothing.
    let task = open(&mut anna).await[0]["id"].as_str().unwrap().to_owned();
    anna.ok("PATCH", &format!("/tasks/{task}"), json!({ "priority": 1 }))
        .await;
    settle(&home.app).await;
    assert_eq!(open(&mut anna).await.len(), 12);
}

#[tokio::test]
async fn asks_before_deleting_much() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    let mut ids = vec![];
    for index in 0..30 {
        let task = json!({ "content": format!("T{index}"), "project_id": garden });
        ids.push(other.task(task).await);
    }
    let token = key(&mut other, "write", Value::Null).await;
    let input = all(&work, &token, &[&garden], json!({}));
    anna.ok("PUT", "/me/sync", input).await;
    settle(&home.app).await;
    for id in &ids {
        other
            .ok("DELETE", &format!("/tasks/{id}"), Value::Null)
            .await;
    }
    settle(&home.app).await;
    let status = sync_of(&mut anna).await;
    assert_eq!(status["state"], "held", "{status}");
    assert_eq!(open(&mut anna).await.len(), 30);
}

#[tokio::test]
async fn a_key_limits_what_is_synced() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    let secret = other.project("Secret").await;
    let rake = other
        .task(json!({ "content": "Rake", "project_id": garden }))
        .await;
    let plan = other
        .task(json!({ "content": "Plan", "project_id": secret }))
        .await;
    let token = key(&mut other, "write", json!([garden])).await;
    let look = json!({ "address": work.url, "token": token });
    let found = anna.ok("POST", "/me/sync/look", look).await;
    assert_eq!(found["projects"].as_array().unwrap().len(), 1);
    assert!(!found.to_string().contains("Secret"));
    let input = all(&work, &token, &[&garden], json!({ "new_there": true }));
    anna.ok("PUT", "/me/sync", input).await;
    settle(&home.app).await;
    assert_eq!(names(&mut anna).await, ["Rake"]);

    // Moved out of sight: it stays, and nothing tells where it is.
    let place = json!({ "project_id": secret });
    other.ok("PATCH", &format!("/tasks/{rake}"), place).await;
    let place = json!({ "content": "Changed" });
    other.ok("PATCH", &format!("/tasks/{plan}"), place).await;
    settle(&home.app).await;
    assert_eq!(names(&mut anna).await, ["Rake"]);
    assert_eq!(sync_of(&mut anna).await["state"], "on");
    // Doesn't work with this key, and doesn't keep the rest from working.
    anna.project("Mine").await;
    let hoe = anna
        .task(json!({ "content": "Hoe", "project_id": garden }))
        .await;
    settle(&home.app).await;
    assert_eq!(other.find(&hoe).await.unwrap()["content"], "Hoe");
    let state = other.state().await;
    assert!(!state["projects"].to_string().contains("Mine"));

    // Others can't use it for what isn't theirs.
    let http = reqwest::Client::new();
    let url = format!("{}/api/sync/v1/changes", work.url);
    let send = async |token: &str, change: Value| {
        let body = json!({ "version": 1, "changes": [change] }).to_string();
        let request = http.post(&url).bearer_auth(token);
        let request = request
            .header("content-type", "application/json")
            .body(body);
        let response = request.send().await.unwrap();
        let status = response.status().as_u16();
        let text = response.text().await.unwrap();
        (
            status,
            serde_json::from_str::<Value>(&text).unwrap_or_default(),
        )
    };
    let change = json!({ "change": "1", "id": plan, "type": "task", "deleted": true });
    let (status, sent) = send(&token, change.clone()).await;
    assert_eq!((status, &sent["results"]["1"]["gone"]), (200, &json!(true)));
    let read = key(&mut other, "read", Value::Null).await;
    assert_eq!(send(&read, change.clone()).await.0, 403);
    assert_eq!(send("nonsense", change).await.0, 401);
    // Not by putting it in a task elsewhere either, which would move it there.
    let vault = other
        .task(json!({ "content": "Vault", "project_id": secret }))
        .await;
    let into = json!({ "change": "4", "id": hoe, "type": "task", "set": { "parent": vault } });
    let (_, sent) = send(&token, into).await;
    assert!(sent["results"]["4"]["error"].is_string(), "{sent}");
    let into = json!({ "change": "5", "id": "y", "type": "task", "new": true,
        "set": { "name": "Sneaky", "project": garden, "parent": vault } });
    let (_, sent) = send(&token, into).await;
    assert!(sent["results"]["5"]["error"].is_string(), "{sent}");
    let hoe = other.find(&hoe).await.unwrap();
    assert_eq!(hoe["project_id"], garden.as_str());
    assert!(!other.state().await.to_string().contains("Sneaky"));
    // Types that are newer aren't understood, which only fails for those.
    let change =
        json!({ "change": "2", "id": "x", "type": "file", "new": true, "set": { "a": 1 } });
    let (status, sent) = send(&token, change).await;
    assert_eq!(status, 200);
    assert!(sent["results"]["2"]["error"].is_string());
    // The same twice is done once.
    let new = json!({ "change": "3", "id": "x", "type": "task", "new": true,
        "set": { "name": "Once", "project": garden, "smell": "nice" } });
    let (_, first) = send(&token, new.clone()).await;
    let (_, second) = send(&token, new).await;
    assert!(first["results"]["3"]["id"].is_string(), "{first}");
    assert_eq!(first, second);
    let state = other.state().await.to_string();
    assert_eq!(state.matches("\"Once\"").count(), 1);
}

#[tokio::test]
async fn does_not_go_around_in_circles() {
    let (one, two, three) = (place().await, place().await, place().await);
    let mut anna = one.server.register("anna", None).await;
    let mut bob = two.server.register("bob", None).await;
    let mut carl = three.server.register("carl", None).await;
    let garden = anna.project("Garden").await;
    let rake = anna
        .task(json!({ "content": "Rake", "project_id": garden }))
        .await;
    let keys = [
        key(&mut anna, "write", Value::Null).await,
        key(&mut bob, "write", Value::Null).await,
        key(&mut carl, "write", Value::Null).await,
    ];
    // From the first to the second to the third, which is fine.
    bob.ok(
        "PUT",
        "/me/sync",
        all(&one, &keys[0], &[&garden], json!({})),
    )
    .await;
    settle(&two.app).await;
    carl.ok(
        "PUT",
        "/me/sync",
        all(&two, &keys[1], &[&garden], json!({})),
    )
    .await;
    settle(&three.app).await;
    carl.ok(
        "PATCH",
        &format!("/tasks/{rake}"),
        json!({ "content": "Rake it" }),
    )
    .await;
    settle(&three.app).await;
    settle(&two.app).await;
    assert_eq!(names(&mut anna).await, ["Rake it"]);

    // Back to where it started, and directly back.
    for (there, key) in [(&three, &keys[2]), (&two, &keys[1])] {
        anna.ok("PUT", "/me/sync", all(there, key, &[&garden], json!({})))
            .await;
        settle(&one.app).await;
        let status = sync_of(&mut anna).await;
        let project = status["projects"].as_array().unwrap().iter();
        let mut project = project.filter(|project| project["id"] == garden.as_str());
        assert_eq!(project.next().unwrap()["included"], false, "{status}");
        assert!(
            status["log"].to_string().contains("already synced"),
            "{status}"
        );
        assert_eq!(names(&mut anna).await, ["Rake it"]);
        anna.ok("DELETE", "/me/sync", Value::Null).await;
    }
}

#[tokio::test]
async fn keeps_who_has_to_do_it() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", json!({})).await);
    let mut bob = home.server.register("bob", Some(&invite)).await;
    let mut other = work.server.register("other", None).await;
    let invite = token(&other.ok("POST", "/invites", json!({})).await);
    let mut robert = work.server.register("bob", Some(&invite)).await;
    let garden = other.project("Garden").await;
    share(&mut other, &garden, "bob").await;
    let (bob_id, robert_id) = (
        id(&bob.state().await["user"]),
        id(&robert.state().await["user"]),
    );
    let task = |name: &str, who: &str| json!({ "content": name, "project_id": garden, "assignee_id": who });
    let rake = other.task(task("Rake", &robert_id)).await;
    let mine = id(&other.state().await["user"]);
    let water = other.task(task("Water", &mine)).await;
    let token = key(&mut other, "write", Value::Null).await;
    anna.ok("PUT", "/me/sync", all(&work, &token, &[&garden], json!({})))
        .await;
    settle(&home.app).await;

    // The user is known, and someone else with the same address after joining here.
    let me = id(&anna.state().await["user"]);
    assert_eq!(anna.find(&water).await.unwrap()["assignee_id"], me.as_str());
    assert!(anna.find(&rake).await.unwrap()["assignee_id"].is_null());
    let people = sync_of(&mut anna).await["people"].clone();
    assert_eq!(people.as_array().unwrap().len(), 1, "{people}");
    assert_eq!(people[0]["id"], robert_id.as_str());
    assert_eq!(people[0]["projects"], json!([garden]));
    assert!(people[0]["suggested"].is_null());
    let link = json!({ "id": robert_id, "user_id": bob_id });
    anna.err("PUT", "/me/sync/people", link.clone(), 400).await;
    share(&mut anna, &garden, "bob").await;
    let people = sync_of(&mut anna).await["people"].clone();
    assert_eq!(people[0]["suggested"], bob_id.as_str());
    let hoe = anna.task(task("Hoe", &bob_id)).await;
    settle(&home.app).await;

    // Tasks that they had already come along, on both sides. Choosing the same is fine.
    assert_eq!(
        sync_of(&mut anna).await["people"][0]["user_id"],
        bob_id.as_str()
    );
    anna.ok("PUT", "/me/sync/people", link).await;
    assert_eq!(
        anna.find(&rake).await.unwrap()["assignee_id"],
        bob_id.as_str()
    );
    settle(&home.app).await;
    assert_eq!(
        other.find(&hoe).await.unwrap()["assignee_id"],
        robert_id.as_str()
    );

    // From here on, both ways.
    let to = |who: Value| json!({ "assignee_id": who });
    anna.ok("PATCH", &format!("/tasks/{water}"), to(json!(bob_id)))
        .await;
    other
        .ok("PATCH", &format!("/tasks/{rake}"), to(json!(mine)))
        .await;
    settle(&home.app).await;
    assert_eq!(
        other.find(&water).await.unwrap()["assignee_id"],
        robert_id.as_str()
    );
    assert_eq!(anna.find(&rake).await.unwrap()["assignee_id"], me.as_str());
    other
        .ok("PATCH", &format!("/tasks/{water}"), to(Value::Null))
        .await;
    anna.ok("PATCH", &format!("/tasks/{rake}"), to(Value::Null))
        .await;
    settle(&home.app).await;
    assert!(anna.find(&water).await.unwrap()["assignee_id"].is_null());
    assert!(other.find(&rake).await.unwrap()["assignee_id"].is_null());
    // Someone else can't change this.
    let link = json!({ "id": robert_id, "user_id": null });
    bob.err("PUT", "/me/sync/people", link.clone(), 404).await;
    anna.ok("PUT", "/me/sync/people", link).await;
}

/// The same server, over a slow connection.
async fn slowly(url: &str) -> String {
    let to = url.strip_prefix("http://").unwrap().to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut from, _)) = listener.accept().await {
            let to = to.clone();
            tokio::spawn(async move {
                let to = tokio::net::TcpStream::connect(to).await.unwrap();
                let ((mut asks, mut hears), (mut tells, mut gets)) =
                    (from.split(), to.into_split());
                let answers = async {
                    let mut part = vec![0; 64 * 1024];
                    while let Ok(size @ 1..) = tells.read(&mut part).await {
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        hears.write_all(&part[..size]).await.unwrap();
                    }
                };
                let _ = tokio::join!(tokio::io::copy(&mut asks, &mut gets), answers);
            });
        }
    });
    format!("http://{address}")
}

/// Asking for it while one is almost done counts too.
#[tokio::test]
async fn syncs_again_when_asked_during_a_sync() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    let token = key(&mut other, "write", Value::Null).await;
    let mut settings = all(&work, &token, &[&garden], json!({}));
    settings["address"] = slowly(&work.url).await.into();
    anna.ok("PUT", "/me/sync", settings).await;
    settle(&home.app).await;

    let now = json!({ "action": "now" });
    anna.ok("PATCH", "/me/sync", now.clone()).await;
    let before = sync_of(&mut anna).await["synced_at"].clone();
    let ask = async {
        tokio::time::sleep(Duration::from_millis(250)).await;
        anna.ok("PATCH", "/me/sync", now).await;
    };
    let (synced, ()) = tokio::join!(home.app.sync_now(), ask);
    synced.unwrap();
    let status = sync_of(&mut anna).await;
    assert_ne!(status["synced_at"], before);
    let next = status["next_at"].as_i64().unwrap();
    assert!(next <= wobbo::db::now(), "it was forgotten");
}

#[tokio::test]
async fn waits_when_the_other_does_not_sync() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    other
        .task(json!({ "content": "Rake", "project_id": garden }))
        .await;
    let token = key(&mut other, "write", Value::Null).await;
    anna.ok("PUT", "/me/sync", all(&work, &token, &[&garden], json!({})))
        .await;
    settle(&home.app).await;
    work.app.set_maintenance(true, "").await.unwrap();
    settle(&home.app).await;
    let status = sync_of(&mut anna).await;
    assert_eq!(status["state"], "on");
    assert!(
        status["problem"].as_str().unwrap().contains("maintenance"),
        "{status}"
    );
    // So that people can see when it goes on.
    assert!(status["next_at"].as_i64().unwrap() > wobbo::db::now());
    let look = json!({ "address": work.url });
    let (_, answer) = anna.call("POST", "/me/sync/check", look.clone()).await;
    assert!(
        answer["error"].as_str().unwrap().contains("in maintenance"),
        "{answer}"
    );
    work.app.set_maintenance(false, "").await.unwrap();
    settle(&home.app).await;
    assert!(sync_of(&mut anna).await["problem"].is_null());

    for on in [false, true] {
        let input = json!({ "account_sync": on });
        other.ok("PATCH", "/admin/options", input).await;
        settle(&home.app).await;
        let problem = sync_of(&mut anna).await["problem"].clone();
        let told = problem
            .as_str()
            .is_some_and(|text| text.contains("turned off"));
        assert_eq!(told, !on, "{problem}");
    }

    // Without the key it stops, and tells that.
    let keys = other.ok("GET", "/me/keys", Value::Null).await;
    let path = format!("/me/keys/{}", keys[0]["id"].as_str().unwrap());
    other.ok("DELETE", &path, Value::Null).await;
    settle(&home.app).await;
    assert_eq!(sync_of(&mut anna).await["state"], "failed");
    assert_eq!(names(&mut anna).await, ["Rake"]);
}

#[tokio::test]
async fn not_into_the_network_of_the_server() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", json!({})).await);
    let mut bob = home.server.register("bob", Some(&invite)).await;
    let mut other = work.server.register("other", None).await;
    let token = key(&mut other, "write", Value::Null).await;
    let look = json!({ "address": work.url, "token": token });
    anna.ok("POST", "/me/sync/look", look.clone()).await;
    // Only administrators can use local addresses.
    bob.err("POST", "/me/sync/look", look, 400).await;
    let check = json!({ "address": work.url });
    bob.err("POST", "/me/sync/check", check, 400).await;
}

#[tokio::test]
async fn finds_the_other_server_first() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let found = |address: &str| json!({ "address": address });

    // Without a protocol, HTTPS doesn't answer here.
    let bare = work.url.trim_start_matches("http://");
    for address in [bare, &format!("{}/?a=b", work.url)] {
        let answer = anna.ok("POST", "/me/sync/check", found(address)).await;
        assert_eq!(answer["address"], json!(work.url));
    }
    // HTTPS isn't left out when someone asks for it.
    let secure = format!("https://{bare}");
    anna.err("POST", "/me/sync/check", found(&secure), 400)
        .await;

    // Something else that answers, and nothing at all.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let page = axum::Router::new().fallback(|| async { "<html>Hello</html>" });
    let page = tokio::spawn(async move { axum::serve(listener, page).await.unwrap() });
    let address = format!("127.0.0.1:{port}");
    anna.err("POST", "/me/sync/check", found(&address), 400)
        .await;
    page.abort();
    let _ = page.await;
    anna.err("POST", "/me/sync/check", found(&address), 400)
        .await;

    // It has to be able to sync.
    let off = json!({ "account_sync": false });
    other.ok("PATCH", "/admin/options", off).await;
    anna.err("POST", "/me/sync/check", found(&work.url), 400)
        .await;
}

#[tokio::test]
async fn gives_everything_to_import_once() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let project = json!({ "name": "Garden", "color": "green", "layout": "list" });
    let garden = id(&other.ok("POST", "/projects", project).await);
    let project = json!({ "name": "Secret", "color": "red", "layout": "list" });
    let secret = id(&other.ok("POST", "/projects", project).await);
    let task = json!({ "content": "Rake", "project_id": garden, "labels": ["outside"] });
    let rake = id(&other.ok("POST", "/tasks", task).await);
    let task = json!({ "content": "Hidden", "project_id": secret, "labels": ["private"] });
    let hidden = id(&other.ok("POST", "/tasks", task).await);
    for task in [&rake, &hidden] {
        let comment = json!({ "content": "About it" });
        let path = format!("/tasks/{task}/comments");
        other.ok("POST", &path, comment).await;
        let path = format!("/tasks/{task}/complete");
        other
            .ok("POST", &path, json!({ "today": "2027-01-02" }))
            .await;
    }
    for name in ["outside", "private"] {
        let label = json!({ "name": name, "color": "blue", "favorite": false });
        other.ok("PUT", "/labels", label).await;
    }

    // Also when syncing is turned off there.
    let off = json!({ "account_sync": false });
    other.ok("PATCH", "/admin/options", off).await;
    let address = json!({ "address": work.url });
    let found = anna
        .ok("POST", "/import/wobbo/check", address.clone())
        .await;
    assert_eq!(found["address"], json!(work.url));

    let with = |token: &str| json!({ "address": work.url, "token": token });
    let all = key(&mut other, "read", Value::Null).await;
    let data = anna.ok("POST", "/import/wobbo", with(&all)).await;
    assert_eq!(data["projects"].as_array().unwrap().len(), 3);
    assert_eq!(data["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(data["completions"].as_array().unwrap().len(), 2);
    assert_eq!(data["user"]["name"], "other");
    assert!(data["user"]["email"].is_null() && data["server"].is_null());

    // Nothing of other projects, wherever it's mentioned.
    let some = key(&mut other, "read", json!([garden])).await;
    let data = anna.ok("POST", "/import/wobbo", with(&some)).await;
    for name in ["projects", "tasks", "comments", "completions", "labels"] {
        assert_eq!(data[name].as_array().unwrap().len(), 1, "{name}: {data}");
    }
    let text = data.to_string();
    for word in [&secret, &hidden, "Secret", "Hidden", "private", "settings"] {
        assert!(!text.contains(word), "{word}: {text}");
    }

    // Keys that can't read, or that don't exist.
    let add = key(&mut other, "add", Value::Null).await;
    for token in [&add, "nothing"] {
        anna.err("POST", "/import/wobbo", with(token), 400).await;
    }
    let closed = json!({ "maintenance": true });
    other.ok("PATCH", "/admin/options", closed).await;
    anna.err("POST", "/import/wobbo/check", address, 400).await;
    anna.err("POST", "/import/wobbo", with(&all), 400).await;
}

struct Random(u64);

impl Random {
    fn below(&mut self, max: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) as usize) % max
    }
}

/// Tasks by their ID, with all that should be the same.
async fn picture(client: &mut Client<'_>, projects: &BTreeSet<String>) -> BTreeMap<String, Value> {
    let tasks = open(client).await.into_iter();
    let tasks = tasks.filter(|task| projects.contains(task["project_id"].as_str().unwrap()));
    tasks
        .map(|task| {
            let fields = [
                "content",
                "description",
                "priority",
                "due_date",
                "due_time",
                "recurrence",
                "labels",
                "project_id",
                "section_id",
                "parent_id",
            ];
            let fields: BTreeMap<_, _> = fields
                .iter()
                .map(|name| (*name, task[*name].clone()))
                .collect();
            (id(&task), json!(fields))
        })
        .collect()
}

async fn something(
    random: &mut Random,
    client: &mut Client<'_>,
    places: &[(String, Option<String>)],
    round: usize,
) {
    let tasks = open(client).await;
    let place = &places[random.below(places.len())];
    if tasks.is_empty() || random.below(5) == 0 {
        let task =
            json!({ "content": format!("T{round}"), "project_id": place.0, "section_id": place.1 });
        client.task(task).await;
        return;
    }
    let task = &tasks[random.below(tasks.len())];
    let other = &tasks[random.below(tasks.len())];
    let path = format!("/tasks/{}", id(task));
    let change = match random.below(10) {
        0 => json!({ "content": format!("Name {round}") }),
        1 => json!({ "description": format!("About {round}") }),
        2 => json!({ "priority": 1 + random.below(4) }),
        3 => json!({ "labels": [format!("l{}", random.below(3))] }),
        4 => {
            json!({ "due_date": "2027-04-01", "due_time": null, "recurrence": "FREQ=MONTHLY;INTERVAL=2" })
        }
        5 => json!({ "due_date": null }),
        6 => json!({ "project_id": place.0, "section_id": place.1, "parent_id": null }),
        7 => {
            // Not possible when it's too deep or a part of itself.
            let change = json!({ "parent_id": id(other) });
            client.call("PATCH", &path, change).await;
            return;
        }
        8 => {
            let today = json!({ "today": "2027-04-01" });
            client.ok("POST", &format!("{path}/complete"), today).await;
            return;
        }
        _ => {
            client.ok("DELETE", &path, Value::Null).await;
            return;
        }
    };
    client.ok("PATCH", &path, change).await;
}

#[tokio::test]
async fn both_end_up_the_same() {
    let seeds = std::env::var("SEEDS").unwrap_or("1 2 3".into());
    for seed in seeds.split_whitespace() {
        let mut random = Random(seed.parse().unwrap());
        let (home, work) = (place().await, place().await);
        let mut anna = home.server.register("anna", None).await;
        let mut other = work.server.register("other", None).await;
        let (garden, shed) = (other.project("Garden").await, other.project("Shed").await);
        let path = format!("/projects/{garden}/sections");
        let section = id(&other.ok("POST", &path, json!({ "name": "Later" })).await);
        let places = [
            (garden.clone(), None),
            (garden.clone(), Some(section)),
            (shed.clone(), None),
        ];
        for index in 0..40 {
            let task = json!({ "content": format!("S{index}"), "project_id": places[index % 3].0,
                "section_id": places[index % 3].1 });
            other.task(task).await;
        }
        let token = key(&mut other, "write", Value::Null).await;
        anna.ok(
            "PUT",
            "/me/sync",
            all(&work, &token, &[&garden, &shed], json!({})),
        )
        .await;
        settle(&home.app).await;
        let projects: BTreeSet<_> = [garden, shed].into();
        for round in 0..12 {
            for step in 0..1 + random.below(4) {
                let number = round * 10 + step;
                match random.below(2) {
                    0 => something(&mut random, &mut anna, &places, number).await,
                    _ => something(&mut random, &mut other, &places, number + 500).await,
                }
            }
            if random.below(3) == 0 {
                work.lose.store(true, Ordering::SeqCst);
            }
            sqlx::query("UPDATE deleted_tasks SET deleted_at = deleted_at - 700000")
                .execute(&home.app.db)
                .await
                .unwrap();
            settle(&home.app).await;
        }
        settle(&home.app).await;
        settle(&home.app).await;
        let status = sync_of(&mut anna).await;
        assert_eq!(status["state"], "on", "seed {seed}: {status}");
        let (here, there) = (
            picture(&mut anna, &projects).await,
            picture(&mut other, &projects).await,
        );
        for (id, task) in &here {
            assert_eq!(
                Some(task),
                there.get(id),
                "seed {seed}, task {id}: {}",
                status["log"]
            );
        }
        assert_eq!(here.len(), there.len(), "seed {seed}: {}", status["log"]);
    }
}

#[tokio::test]
async fn leaves_what_belongs_to_others() {
    let (home, work) = (place().await, place().await);
    let mut ben = home.server.register("ben", None).await;
    let invite = token(&ben.ok("POST", "/invites", json!({})).await);
    let mut anna = home.server.register("anna", Some(&invite)).await;
    let mut other = work.server.register("other", None).await;
    let garden = anna.project("Garden").await;
    share(&mut anna, &garden, "ben").await;
    let mow = anna
        .task(json!({ "content": "Mow", "project_id": garden }))
        .await;
    let notes = format!("/tasks/{mow}/comments");
    anna.ok("POST", &notes, json!({ "content": "From Anna" }))
        .await;
    ben.ok("POST", &notes, json!({ "content": "From Ben" }))
        .await;
    let token = key(&mut other, "write", Value::Null).await;
    let input = all(&work, &token, &[], json!({ "here": [garden] }));
    ben.ok("PUT", "/me/sync", input).await;
    settle(&home.app).await;
    assert!(other.find(&mow).await.is_some());

    // Both are from the same person there.
    sqlx::query("UPDATE comments SET content = content || ', changed'")
        .execute(&work.app.db)
        .await
        .unwrap();
    let name = json!({ "name": "Renamed" });
    other
        .ok("PATCH", &format!("/projects/{garden}"), name)
        .await;
    let change = json!({ "content": "Mow it" });
    other.ok("PATCH", &format!("/tasks/{mow}"), change).await;
    settle(&home.app).await;
    assert_eq!(anna.find(&mow).await.unwrap()["content"], "Mow it");
    let found: Vec<String> = sqlx::query_scalar("SELECT content FROM comments ORDER BY content")
        .fetch_all(&home.app.db)
        .await
        .unwrap();
    assert_eq!(found, ["From Anna", "From Ben, changed"]);
    let projects = anna.state().await["projects"].clone();
    let project =
        (projects.as_array().unwrap().iter()).find(|project| project["id"] == garden.as_str());
    assert_eq!(project.unwrap()["name"], "Garden");
}

#[tokio::test]
async fn ends_with_all_other_access() {
    let (home, work) = (place().await, place().await);
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = anna.project("Garden").await;
    let token = key(&mut other, "write", Value::Null).await;
    let input = all(&work, &token, &[], json!({ "here": [garden] }));
    anna.ok("PUT", "/me/sync", input).await;
    for (revoke, left) in [(false, 1), (true, 0)] {
        let change = json!({ "current": "correct horse", "password": "correct horse", "revoke_keys": revoke });
        anna.ok("POST", "/me/password", change).await;
        let syncs: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM account_syncs")
            .fetch_one(&home.app.db)
            .await
            .unwrap();
        assert_eq!(syncs, left);
    }
    settle(&home.app).await;
}

#[tokio::test]
async fn refuses_a_lot_of_nothing() {
    let work = place().await;
    let mut other = work.server.register("other", None).await;
    let token = key(&mut other, "write", Value::Null).await;
    let changes = vec![json!({}); 400_001];
    let response = reqwest::Client::new()
        .post(format!("{}/api/sync/v1/changes", work.url))
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(json!({ "version": 1, "changes": changes }).to_string())
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 400);
    assert!(response.text().await.unwrap().contains("too much at once"));
}

#[tokio::test]
async fn goes_back_along_with_a_restored_server() {
    let dir = std::env::temp_dir().join(format!("wobbo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let backups = dir.join("backups");
    let (home, work) = (
        place().await,
        place_with(|config| {
            config.backup_dir = Some(backups);
            // One in memory can't be copied to a file.
            if config.database_url.starts_with("sqlite:") {
                config.database_url = format!("sqlite://{}/a.db?mode=rwc", dir.display());
            }
        })
        .await,
    );
    let mut anna = home.server.register("anna", None).await;
    let mut other = work.server.register("other", None).await;
    let garden = other.project("Garden").await;
    let rake = other
        .task(json!({ "content": "Rake", "project_id": garden }))
        .await;
    let token = key(&mut other, "write", Value::Null).await;
    anna.ok("PUT", "/me/sync", all(&work, &token, &[&garden], json!({})))
        .await;
    settle(&home.app).await;
    let backup = dir.join("monday.db");
    work.app.backup(&backup).await.unwrap();

    let renamed = json!({ "content": "Rake the leaves" });
    other.ok("PATCH", &format!("/tasks/{rake}"), renamed).await;
    other
        .task(json!({ "content": "Seeds", "project_id": garden }))
        .await;
    settle(&home.app).await;
    assert_eq!(names(&mut anna).await, ["Rake the leaves", "Seeds"]);

    work.app.restore(&backup).await.unwrap();
    assert_eq!(names(&mut other).await, ["Rake"]);
    settle(&home.app).await;
    // What is not in the backup isn't deleted elsewhere because of that.
    assert_eq!(names(&mut anna).await, ["Rake", "Seeds"]);
    // And they go on from there.
    let here = open(&mut anna).await[0]["project_id"].clone();
    anna.task(json!({ "content": "Hoe", "project_id": here }))
        .await;
    settle(&home.app).await;
    let there = names(&mut other).await;
    assert!(there.contains(&"Hoe".to_owned()), "{there:?}");
    assert!(there.contains(&"Rake".to_owned()), "{there:?}");
    std::fs::remove_dir_all(dir).ok();
}
