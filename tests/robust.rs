//! What happens when people do things at the same time, or in an odd order.

mod common;

use common::{Client, Server, app_with, id, registration, server, server_with};
use futures_util::future::join_all;
use serde_json::{Value, json};

/// The same person, in another tab.
fn tab<'a>(client: &Client<'a>) -> Client<'a> {
    Client {
        server: client.server,
        cookie: client.cookie.clone(),
        user: None,
    }
}

/// Send requests at the same time. Returns the status codes in order.
async fn together(client: &Client<'_>, requests: Vec<(&str, String, Value)>) -> Vec<u16> {
    let all = requests.into_iter().map(async |(method, path, body)| {
        let (status, _) = tab(client).call(method, &path, body).await;
        status.as_u16()
    });
    join_all(all).await
}

#[tokio::test(flavor = "multi_thread")]
async fn edits_at_the_same_time_are_all_kept() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    for round in 0..10 {
        let task = anna.task(json!({ "content": "Old" })).await;
        let path = format!("/tasks/{task}");
        let name = format!("New {round}");
        let changes = vec![
            ("PATCH", path.clone(), json!({ "content": name })),
            ("PATCH", path.clone(), json!({ "due_date": "2027-01-05" })),
            ("PATCH", path.clone(), json!({ "priority": 1 })),
            ("PATCH", path, json!({ "labels": ["a"] })),
        ];
        assert_eq!(together(&anna, changes).await, [200; 4]);
        let task = anna.find(&task).await.unwrap();
        assert_eq!(task["content"], name);
        assert_eq!(task["due_date"], "2027-01-05");
        assert_eq!(task["priority"], 1);
        assert_eq!(task["labels"], json!(["a"]));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn requests_sent_twice_at_once_count_once() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    for _ in 0..10 {
        let id = uuid::Uuid::new_v4().to_string();
        let new = json!({ "id": id, "content": "Daily", "due_date": "2027-01-05", "recurrence": "FREQ=DAILY" });
        let create = vec![("POST", "/tasks".to_owned(), new); 4];
        assert_eq!(together(&anna, create).await, [200; 4]);
        let complete = json!({ "today": "2027-01-05", "due_date": "2027-01-05" });
        let complete = vec![("POST", format!("/tasks/{id}/complete"), complete); 4];
        assert_eq!(together(&anna, complete).await, [204; 4]);
        assert_eq!(anna.find(&id).await.unwrap()["due_date"], "2027-01-06");
    }
    assert_eq!(anna.ok("GET", "/stats", Value::Null).await["total"], 10);
}

#[tokio::test(flavor = "multi_thread")]
async fn tasks_can_not_end_up_inside_each_other() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    for _ in 0..15 {
        let a = anna.task(json!({ "content": "A" })).await;
        let b = anna.task(json!({ "content": "B" })).await;
        let moves = vec![
            ("PATCH", format!("/tasks/{a}"), json!({ "parent_id": b })),
            ("PATCH", format!("/tasks/{b}"), json!({ "parent_id": a })),
        ];
        let mut statuses = together(&anna, moves).await;
        statuses.sort();
        assert_eq!(statuses, [200, 400]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn reordering_in_opposite_ways_works() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut ids = vec![];
    for n in 0..20 {
        ids.push(anna.task(json!({ "content": format!("T{n}") })).await);
    }
    let backwards: Vec<_> = ids.iter().rev().cloned().collect();
    for _ in 0..5 {
        let orders = [&ids, &backwards, &ids, &backwards];
        let orders = orders.map(|ids| ("POST", "/tasks/reorder".to_owned(), json!({ "ids": ids })));
        assert_eq!(together(&anna, orders.into()).await, [204; 4]);
    }
    // One of them came last, and applies completely.
    let state = anna.state().await;
    let order: Vec<_> = state["tasks"].as_array().unwrap().iter().map(id).collect();
    assert!(order == ids || order == backwards);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_one_person_can_be_first() {
    let server = server().await;
    let names = ["anna", "ben", "carl", "dora"];
    let all = names.map(async |name| {
        let mut client = server.client();
        let new = registration(name, None);
        client.call("POST", "/auth/register", new).await.0.as_u16()
    });
    let mut statuses = join_all(all).await;
    statuses.sort();
    assert_eq!(statuses, [200, 403, 403, 403]);
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_always_an_administrator() {
    for _ in 0..5 {
        let server = server_with(|config| config.open_signup = true).await;
        let mut anna = server.register("anna", None).await;
        let mut ben = server.register("ben", None).await;
        let anna_id = id(&anna.state().await["user"]);
        let ben_id = id(&ben.state().await["user"]);
        let admin = |is_admin: bool| json!({ "is_admin": is_admin });
        anna.ok("PATCH", &format!("/admin/users/{ben_id}"), admin(true))
            .await;
        let (a, b) = (
            format!("/admin/users/{ben_id}"),
            format!("/admin/users/{anna_id}"),
        );
        let (a, b) = tokio::join!(
            anna.call("PATCH", &a, admin(false)),
            ben.call("PATCH", &b, admin(false))
        );
        assert!(a.0.is_success() != b.0.is_success(), "{a:?} {b:?}");
    }
}

#[tokio::test]
async fn invites_depend_on_who_made_them() {
    let server = server_with(|config| config.open_signup = false).await;
    let mut anna = server.register("anna", None).await;
    let make = |uses: i64| json!({ "max_uses": uses });
    let first = anna.ok("POST", "/invites", make(5)).await;
    let mut ben = server.register("ben", first["token"].as_str()).await;
    let ben_path = format!("/admin/users/{}", id(&ben.state().await["user"]));
    anna.ok("PATCH", &ben_path, json!({ "is_admin": true }))
        .await;
    let invite = ben.ok("POST", "/invites", make(5)).await;
    let token = invite["token"].as_str().unwrap().to_owned();
    server.register("carl", Some(&token)).await;

    anna.ok("PATCH", &ben_path, json!({ "is_admin": false }))
        .await;
    let mut dora = server.client();
    let new = registration("dora", Some(&token));
    dora.err("POST", "/auth/register", new.clone(), 403).await;
    anna.ok(
        "PATCH",
        &ben_path,
        json!({ "is_admin": true, "disabled": true }),
    )
    .await;
    dora.err("POST", "/auth/register", new.clone(), 404).await;
    anna.ok("PATCH", &ben_path, json!({ "disabled": false }))
        .await;
    dora.ok("POST", "/auth/register", new).await;
}

#[tokio::test]
async fn restores_subtasks_to_where_their_parent_is() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let home = anna.project("Home").await;
    let work = anna.project("Work").await;
    let parent = anna
        .task(json!({ "content": "Parent", "project_id": home }))
        .await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": parent }))
        .await;
    let below = anna
        .task(json!({ "content": "Below", "parent_id": child }))
        .await;
    let (path, restore) = (format!("/tasks/{child}"), format!("/tasks/{child}/restore"));

    // Moved and completed since.
    anna.ok("DELETE", &path, Value::Null).await;
    let parent_path = format!("/tasks/{parent}");
    anna.ok("PATCH", &parent_path, json!({ "project_id": work }))
        .await;
    let today = json!({ "today": "2027-01-05" });
    anna.ok("POST", &format!("/tasks/{parent}/complete"), today)
        .await;
    anna.ok("POST", &restore, Value::Null).await;
    for task in [&parent, &child, &below] {
        let task = anna.find(task).await.unwrap();
        assert_eq!(
            (&task["project_id"], &task["completed_at"]),
            (&json!(work), &Value::Null)
        );
    }

    // Would be too deep by now.
    anna.ok("DELETE", &path, Value::Null).await;
    let mut top = anna.task(json!({ "content": "Top" })).await;
    for n in 0..4 {
        top = anna
            .task(json!({ "content": format!("Level {n}"), "parent_id": top }))
            .await;
    }
    anna.ok("PATCH", &parent_path, json!({ "parent_id": top }))
        .await;
    anna.ok("POST", &restore, Value::Null).await;
    assert_eq!(anna.find(&child).await.unwrap()["parent_id"], Value::Null);
    assert_eq!(anna.find(&below).await.unwrap()["parent_id"], json!(child));
}

#[tokio::test]
async fn a_late_request_does_not_bring_back_what_was_deleted() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let new = json!({ "id": uuid::Uuid::new_v4().to_string(), "content": "Once" });
    let task = anna.task(new.clone()).await;
    anna.ok("DELETE", &format!("/tasks/{task}"), Value::Null)
        .await;
    assert_eq!(anna.task(new).await, task);
    assert!(anna.find(&task).await.is_none());
}

#[tokio::test]
async fn accepts_odd_characters() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = anna
        .task(json!({ "content": "a\0b", "description": "c\0d", "labels": ["e\0f"] }))
        .await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["content"], "ab");
    assert_eq!(found["description"], "cd");
    assert_eq!(found["labels"], json!(["ef"]));
    let (status, _) = anna.call("GET", "/tasks/%00/comments", Value::Null).await;
    assert!(status.is_client_error());
    let labels: Vec<_> = (0..101).map(|n| n.to_string()).collect();
    let many = json!({ "content": "Many", "labels": labels });
    anna.err("POST", "/tasks", many, 400).await;
}

#[tokio::test]
async fn imports_keep_old_dates() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let (created, completed) = (1_580_000_000_000i64, 1_590_000_000_000i64);
    let task = json!({ "task": { "content": "Long ago", "at": created }, "completed_at": completed, "comments": [] });
    let project = json!({
        "id": uuid::Uuid::new_v4().to_string(), "inbox": false, "name": "Old", "color": "blue",
        "layout": "list", "archived": false, "sections": [], "tasks": [task],
    });
    anna.ok("POST", "/import", json!({ "projects": [project] }))
        .await;
    let done = anna.ok("GET", "/tasks/completed", Value::Null).await;
    assert_eq!(done[0]["created_at"], created);
    assert_eq!(done[0]["completed_at"], completed);
}

#[tokio::test]
async fn guessing_passwords_has_limits() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let login = |password: &str| json!({ "email": "anna@example.com", "password": password });
    let mut other = server.client();
    for _ in 0..10 {
        other.err("POST", "/auth/login", login("guess"), 401).await;
    }
    other
        .err("POST", "/auth/login", login("correct horse"), 429)
        .await;
    // That doesn't bother Anna, who is signed in.
    let change = json!({ "current": "correct horse", "password": "battery staple" });
    anna.ok("POST", "/me/password", change).await;
}

#[tokio::test]
async fn changing_a_password_can_end_all_access() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let key = json!({ "name": "Script", "access": "write" });
    let ntfy = json!({ "url": "https://ntfy.example.com/anna" });
    anna.ok("PUT", "/me/notifications/ntfy", ntfy).await;
    for revoke in [false, true] {
        anna.ok("POST", "/me/keys", key.clone()).await;
        let change = json!({ "current": "correct horse", "password": "correct horse", "revoke_keys": revoke });
        anna.ok("POST", "/me/password", change).await;
        let left = anna.ok("GET", "/me/keys", Value::Null).await;
        assert_eq!(left.as_array().unwrap().is_empty(), revoke);
        let targets = anna.ok("GET", "/me/notifications", Value::Null).await;
        assert_eq!(targets["ntfy"].is_null(), revoke, "{targets}");
    }
}

#[tokio::test]
async fn an_inbox_import_arrives_once() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let tasks: Vec<_> = (["A", "B", "C"].iter())
        .map(|content| json!({ "task": { "content": content }, "comments": [] }))
        .collect();
    let import = json!({ "projects": [{
        "id": uuid::Uuid::new_v4().to_string(), "inbox": true, "name": "Import", "color": "teal",
        "layout": "list", "archived": false, "sections": [], "tasks": tasks,
    }] });
    anna.ok("POST", "/import", import.clone()).await;
    anna.ok("POST", "/import", import.clone()).await;
    let state = anna.state().await;
    let tasks = state["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), 3);
    let first = tasks.iter().find(|task| task["content"] == "A").unwrap();
    let path = format!("/tasks/{}", first["id"].as_str().unwrap());
    anna.ok("DELETE", &path, Value::Null).await;
    // It is sent again when the answer got lost.
    anna.ok("POST", "/import", import).await;
    assert_eq!(anna.state().await["tasks"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn single_sign_on_can_be_disconnected() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let set = |sql: &'static str| sqlx::query(sql).execute(&app.db);
    set("UPDATE users SET oidc_subject = 'someone'")
        .await
        .unwrap();
    assert_eq!(anna.state().await["user"]["has_sso"], true);
    let wrong = json!({ "password": "not the password" });
    anna.err("DELETE", "/me/sso", wrong.clone(), 400).await;
    anna.err("DELETE", "/me/sso", json!({}), 400).await;
    assert_eq!(anna.state().await["user"]["has_sso"], true);
    // There is nothing to connect to here.
    anna.err("POST", "/me/sso", wrong, 404).await;
    anna.ok("DELETE", "/me/sso", json!({ "password": "correct horse" }))
        .await;
    assert_eq!(anna.state().await["user"]["has_sso"], false);
    // Never the only way in.
    set("UPDATE users SET oidc_subject = 'someone', password_hash = NULL")
        .await
        .unwrap();
    anna.err("DELETE", "/me/sso", json!({}), 400).await;
}
