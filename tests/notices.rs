//! The panel with notifications in the app.

mod common;

use common::{Client, Server, app_with, id, token};
use serde_json::{Value, json};

const NONE: Value = Value::Null;

/// What is in the panel, as the kind, name and whether it was read.
async fn panel(client: &mut Client<'_>) -> Vec<(String, String, bool)> {
    let page = client.ok("GET", "/notices", NONE).await;
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            (
                text(&item["kind"]),
                text(&item["name"]),
                !item["read_at"].is_null(),
            )
        })
        .collect()
}

async fn unread(client: &mut Client<'_>) -> usize {
    client.state().await["unread"].as_array().unwrap().len()
}

fn new(kind: &str, name: &str) -> (String, String, bool) {
    (kind.into(), name.into(), false)
}

fn seen(kind: &str, name: &str) -> (String, String, bool) {
    (kind.into(), name.into(), true)
}

/// Two people that share a project. Nobody set up anything to be notified.
async fn share(server: &Server) -> (Client<'_>, Client<'_>, String, String) {
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}/invites");
    let invite = anna
        .ok("POST", &path, json!({ "allow_signup": true }))
        .await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    let bob_id = id(&bob.state().await["user"]);
    (anna, bob, project, bob_id)
}

#[tokio::test]
async fn projects_get_another_owner() {
    let app = app_with(|_| ()).await;
    let server = Server(app.clone().router());
    let (mut anna, mut bob, _, bob_id) = share(&server).await;
    let project = anna.project("Trip").await;
    let (members, owner) = (
        format!("/projects/{project}/members"),
        format!("/projects/{project}/owner"),
    );
    let to_bob = json!({ "user_id": bob_id });
    // Not someone who isn't in it.
    anna.err("PUT", &owner, to_bob.clone(), 400).await;
    let email = json!({ "email": "bob@example.com" });
    anna.ok("POST", &members, email).await;
    assert_eq!(panel(&mut bob).await, [new("added", "Trip")]);
    bob.err("PUT", &owner, to_bob.clone(), 403).await;
    let anna_id = id(&anna.state().await["user"]);
    let to_anna = json!({ "user_id": anna_id });
    anna.err("PUT", &owner, to_anna.clone(), 400).await;
    let inbox = id(&anna.state().await["projects"][0]);
    let path = format!("/projects/{inbox}/owner");
    anna.err("PUT", &path, to_bob.clone(), 400).await;

    let rights = json!({ "name": "All", "view": true });
    let links = format!("/projects/{project}/links");
    let link = anna.ok("POST", &links, rights).await;
    let shared = format!("/shared/{}", link["token"].as_str().unwrap());
    let invites = format!("/projects/{project}/invites");
    let invite = token(&anna.ok("POST", &invites, json!({})).await);

    anna.ok("PUT", &owner, to_bob.clone()).await;
    assert_eq!(panel(&mut bob).await, [new("owner", "Trip")]);
    // The previous one stays, as any other member.
    anna.err("DELETE", &format!("/projects/{project}"), NONE, 403)
        .await;
    anna.err("PUT", &owner, to_bob, 403).await;
    anna.task(json!({ "content": "Pack", "project_id": project }))
        .await;
    anna.err("GET", &links, NONE, 403).await;
    // The links still work, and are up to the new one.
    assert_eq!(bob.ok("GET", &links, NONE).await[0]["id"], link["id"]);
    server.client().ok("GET", &shared, NONE).await;
    let about = server
        .client()
        .ok("GET", &format!("/invites/{invite}"), NONE)
        .await;
    assert_eq!(about["inviter"], "bob");
    assert_eq!(about["allow_signup"], false);
    let revoke = format!("/invites/{invite}");
    bob.ok("DELETE", &revoke, NONE).await;
    assert_eq!(bob.ok("GET", &invites, NONE).await, json!([]));

    // Only the latest about a project is there.
    bob.ok("PUT", &owner, to_anna).await;
    assert_eq!(panel(&mut anna).await[0], new("owner", "Trip"));
    let path = format!("{members}/{bob_id}");
    anna.ok("DELETE", &path, NONE).await;
    assert_eq!(panel(&mut bob).await, []);
}

#[tokio::test]
async fn shows_what_others_do() {
    let app = app_with(|_| ()).await;
    let server = Server(app.clone().router());
    let (mut anna, mut bob, project, bob_id) = share(&server).await;
    assert_eq!(panel(&mut anna).await, [new("joined", "Home")]);
    assert_eq!(unread(&mut bob).await, 0);

    let task = json!({ "content": "Dishes", "project_id": project, "assignee_id": bob_id });
    let dishes = anna.task(task.clone()).await;
    let comments = format!("/tasks/{dishes}/comments");
    anna.ok("POST", &comments, json!({ "content": "Today?" }))
        .await;
    // Things that someone does themselves are no news.
    bob.ok("POST", &comments, json!({ "content": "Sure" }))
        .await;
    let both = [new("comment", "Dishes"), new("assigned", "Dishes")];
    assert_eq!(panel(&mut bob).await, both);
    assert_eq!(bob.state().await["unread"], json!([dishes, dishes]));
    assert_eq!(panel(&mut anna).await[0], new("comment", "Dishes"));

    // One, by task, and everything up to one.
    let page = bob.ok("GET", "/notices?limit=1", NONE).await;
    let latest = id(&page["items"][0]);
    assert_eq!(page["next_cursor"], latest);
    let older = format!("/notices?cursor={latest}");
    let older = bob.ok("GET", &older, NONE).await;
    assert_eq!(older["items"][0]["kind"], "assigned");
    assert_eq!(older["next_cursor"], NONE);
    // Of someone else.
    anna.ok("POST", "/notices/read", json!({ "ids": [latest] }))
        .await;
    assert_eq!(unread(&mut bob).await, 2);
    bob.ok("POST", "/notices/read", json!({ "ids": [latest] }))
        .await;
    let half = [seen("comment", "Dishes"), new("assigned", "Dishes")];
    assert_eq!(panel(&mut bob).await, half);
    bob.ok("POST", "/notices/read", json!({ "until": latest }))
        .await;
    assert_eq!(unread(&mut bob).await, 0);
    anna.ok("POST", "/notices/read", json!({ "task_id": dishes }))
        .await;
    assert_eq!(panel(&mut anna).await[1], new("joined", "Home"));
    bob.err("POST", "/notices/read", json!({}), 400).await;

    // What was taken back or is done needs no attention.
    let path = format!("/tasks/{}", anna.task(task.clone()).await);
    assert_eq!(unread(&mut bob).await, 1);
    anna.ok("PATCH", &path, json!({ "assignee_id": null }))
        .await;
    assert_eq!(panel(&mut bob).await.len(), 2);
    let done = anna.task(task.clone()).await;
    bob.ok(
        "POST",
        &format!("/tasks/{done}/complete"),
        json!({ "today": "2026-12-30" }),
    )
    .await;
    assert_eq!(panel(&mut bob).await[0], seen("assigned", "Dishes"));

    // Along with what it is part of too.
    let top = anna
        .task(json!({ "content": "Clean", "project_id": project }))
        .await;
    let mut part = task.clone();
    part["parent_id"] = json!(top);
    anna.task(part).await;
    assert_eq!(unread(&mut bob).await, 1);
    let today = json!({ "today": "2026-12-30" });
    anna.ok("POST", &format!("/tasks/{top}/complete"), today)
        .await;
    assert_eq!(unread(&mut bob).await, 0);

    // It was made without a connection, and only arrives now.
    let mut late = task.clone();
    late["at"] = json!(chrono::Utc::now().timestamp_millis() - 3 * 3_600_000);
    let late = anna.task(late).await;
    assert_eq!(unread(&mut bob).await, 1);
    bob.ok("POST", "/notices/read", json!({ "task_id": late }))
        .await;
    // Coming back from the trash isn't news.
    anna.ok("DELETE", &format!("/tasks/{late}"), NONE).await;
    anna.ok("POST", &format!("/tasks/{late}/restore"), NONE)
        .await;
    assert_eq!(unread(&mut bob).await, 0);

    // Without access there is nothing to see.
    anna.task(task).await;
    assert_eq!(unread(&mut bob).await, 1);
    let member = format!("/projects/{project}/members/{bob_id}");
    anna.ok("DELETE", &member, NONE).await;
    assert_eq!(panel(&mut bob).await, []);
    assert_eq!(unread(&mut bob).await, 0);
}

#[tokio::test]
async fn shows_what_is_due() {
    let app = app_with(|_| ()).await;
    let server = Server(app.clone().router());
    let (mut anna, mut bob, project, bob_id) = share(&server).await;
    anna.ok("POST", "/notices/read", json!({ "until": "zzzz" }))
        .await;
    let at = chrono::Utc::now() - chrono::Duration::minutes(5);
    let task = json!({
        "content": "Oven", "project_id": project, "assignee_id": bob_id,
        "due_date": at.format("%Y-%m-%d").to_string(), "due_time": at.format("%H:%M").to_string(),
    });
    let oven = bob.task(task).await;
    for _ in 0..2 {
        sqlx::query("UPDATE notify_server SET checked_at = $1")
            .bind(chrono::Utc::now().timestamp_millis() - 10 * 60_000)
            .execute(&app.db)
            .await
            .unwrap();
        app.queue_reminders().await.unwrap();
    }
    assert_eq!(panel(&mut bob).await, [new("due", "Oven")]);
    assert_eq!(unread(&mut anna).await, 0);
    // Moving it is enough of an answer.
    let later = json!({ "due_date": "2099-01-01" });
    bob.ok("PATCH", &format!("/tasks/{oven}"), later).await;
    assert_eq!(panel(&mut bob).await, [seen("due", "Oven")]);
}
