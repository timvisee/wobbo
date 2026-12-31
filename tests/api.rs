//! Tests of what the web interface uses, see `common` for how they run.

mod common;

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use common::*;
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

#[tokio::test]
async fn first_user_is_admin_and_others_need_an_invite() {
    let server = server().await;
    let mut anyone = server.client();
    assert_eq!(
        anyone.ok("GET", "/auth", Value::Null).await["needs_setup"],
        true
    );
    anyone.err("GET", "/state", Value::Null, 401).await;

    let mut admin = server.register("anna", None).await;
    let state = admin.state().await;
    assert_eq!(state["user"]["is_admin"], true);
    assert_eq!(state["projects"][0]["is_inbox"], true);
    assert_eq!(
        anyone.ok("GET", "/auth", Value::Null).await["needs_setup"],
        false
    );

    anyone
        .err("POST", "/auth/register", registration("bob", None), 403)
        .await;
    anyone
        .err(
            "POST",
            "/auth/register",
            registration("bob", Some("bogus")),
            404,
        )
        .await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    assert_eq!(bob.state().await["user"]["is_admin"], false);
    // Links work once.
    anyone
        .err(
            "POST",
            "/auth/register",
            registration("carl", Some(&invite)),
            404,
        )
        .await;
    bob.err("POST", "/invites", Value::Null, 403).await;
    bob.err("GET", "/admin/users?sort=joined", Value::Null, 403)
        .await;
}

#[tokio::test]
async fn open_signup_and_disabled_passwords() {
    let server = server_with(|config| config.open_signup = true).await;
    server.register("anna", None).await;
    let mut bob = server.register("bob", None).await;
    assert_eq!(bob.state().await["user"]["is_admin"], false);
    bob.err("POST", "/auth/register", registration("bob", None), 409)
        .await;

    let server = server_with(|config| config.password_login = false).await;
    server
        .client()
        .err("POST", "/auth/register", registration("anna", None), 403)
        .await;
}

#[tokio::test]
async fn single_sign_on_settings() {
    let server = server_with(|config| {
        config.oidc = Some(wobbo::config::OidcConfig {
            issuer: "https://auth.example.com".into(),
            client_id: "wobbo".into(),
            client_secret: "secret".into(),
            name: "Authelia".into(),
            button: "Sign in with Authelia".into(),
            auto_redirect: false,
            logout_url: None,
            scopes: Vec::new(),
            groups_claim: "groups".into(),
            allowed_groups: Vec::new(),
            admin_groups: vec!["admins".into()],
            auto_register: false,
            link_by_email: false,
        })
    })
    .await;
    let info = server.client().ok("GET", "/auth", Value::Null).await;
    assert_eq!(info["sso_button"], "Sign in with Authelia");
    // Accounts with a password aren't in any group.
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    server.register("ben", invite["token"].as_str()).await;
    let users = anna
        .ok("GET", "/admin/users?sort=joined", Value::Null)
        .await;
    assert_eq!(users["admin_by_group"], true);
    let ben = users["users"][0]["id"].as_str().unwrap();
    let input = json!({ "is_admin": true });
    anna.ok("PATCH", &format!("/admin/users/{ben}"), input)
        .await;
}

#[tokio::test]
async fn sessions_and_passwords() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut other = server.client();
    let login = |password: &str| json!({ "email": "Anna@Example.com ", "password": password });
    other.err("POST", "/auth/login", login("wrong"), 401).await;
    other
        .ok("POST", "/auth/login", login("correct horse"))
        .await;
    other.state().await;

    let change = json!({ "current": "wrong", "password": "battery staple" });
    anna.err("POST", "/me/password", change, 400).await;
    for weak in ["short", "Password1!", "anna1234"] {
        let change = json!({ "current": "correct horse", "password": weak });
        anna.err("POST", "/me/password", change, 400).await;
    }
    let change = json!({ "current": "correct horse", "password": "battery staple" });
    anna.ok("POST", "/me/password", change).await;
    anna.state().await;
    other.err("GET", "/state", Value::Null, 401).await;

    let session = anna.cookie.clone();
    anna.ok("POST", "/auth/logout", Value::Null).await;
    anna.cookie = session;
    anna.err("GET", "/state", Value::Null, 401).await;

    for _ in 0..10 {
        other.err("POST", "/auth/login", login("guess"), 401).await;
    }
    other
        .err("POST", "/auth/login", login("battery staple"), 429)
        .await;
}

#[tokio::test]
async fn admin_manages_users() {
    let server = server().await;
    let mut admin = server.register("anna", None).await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let admin_id = id(&admin.state().await["user"]);
    let bob_id = id(&bob.state().await["user"]);

    admin
        .err(
            "PATCH",
            &format!("/admin/users/{admin_id}"),
            json!({ "disabled": true }),
            400,
        )
        .await;

    let reset = token(
        &admin
            .ok("POST", &format!("/admin/users/{bob_id}/reset"), Value::Null)
            .await,
    );
    let mut visitor = server.client();
    // Looking at the link tells who it is for, and doesn't use it up.
    let page = format!("/auth/reset/{reset}");
    for _ in 0..2 {
        let shown = visitor.ok("GET", &page, Value::Null).await;
        assert_eq!(shown["email"], "bob@example.com");
    }
    let body = json!({ "token": reset, "password": "a new password" });
    visitor.ok("POST", "/auth/reset", body.clone()).await;
    visitor.state().await;
    bob.err("GET", "/state", Value::Null, 401).await;
    visitor.err("POST", "/auth/reset", body, 400).await;
    visitor.err("GET", &page, Value::Null, 400).await;

    admin
        .ok(
            "PATCH",
            &format!("/admin/users/{bob_id}"),
            json!({ "disabled": true }),
        )
        .await;
    visitor.err("GET", "/state", Value::Null, 401).await;
    let login = json!({ "email": "bob@example.com", "password": "a new password" });
    visitor.err("POST", "/auth/login", login.clone(), 401).await;
    admin
        .ok(
            "PATCH",
            &format!("/admin/users/{bob_id}"),
            json!({ "disabled": false }),
        )
        .await;
    visitor.ok("POST", "/auth/login", login).await;
}

#[tokio::test]
async fn task_fields() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = anna
        .task(json!({
            "content": " Water plants ", "priority": 1, "due_date": "2026-01-05", "due_time": "17:00",
            "recurrence": "FREQ=WEEKLY", "labels": ["@home", "slow day", "home"],
        }))
        .await;
    let path = format!("/tasks/{task}");
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["content"], "Water plants");
    assert_eq!(found["labels"], json!(["home", "slow-day"]));
    assert_eq!(found["priority"], 1);

    // Omitted fields are kept, null clears.
    anna.ok("PATCH", &path, json!({ "description": "All of them" }))
        .await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(
        (&found["due_time"], &found["description"]),
        (&json!("17:00"), &json!("All of them"))
    );
    anna.ok("PATCH", &path, json!({ "due_date": null })).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(
        (&found["due_time"], &found["recurrence"]),
        (&Value::Null, &Value::Null)
    );

    for bad in [
        json!({ "content": "  " }),
        json!({ "priority": 5 }),
        json!({ "due_date": "2026-02-30" }),
        json!({ "due_date": "2026-2-3" }),
        json!({ "due_date": "2026-01-05", "due_time": "25:00" }),
        json!({ "due_date": "2026-01-05", "recurrence": "FREQ=NEVER" }),
        json!({ "section_id": "nope" }),
    ] {
        anna.err("PATCH", &path, bad, 400).await;
    }
    anna.ok("DELETE", &path, Value::Null).await;
    assert!(anna.find(&task).await.is_none());
}

#[tokio::test]
async fn completing_and_reopening() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let today = json!({ "today": "2026-01-05" });
    let parent = anna.task(json!({ "content": "Parent" })).await;
    let first = anna
        .task(json!({ "content": "First", "parent_id": parent }))
        .await;
    let second = anna
        .task(json!({ "content": "Second", "parent_id": parent }))
        .await;
    // Completed subtasks stay visible under their open parent.
    anna.ok("POST", &format!("/tasks/{first}/complete"), today.clone())
        .await;
    assert!(anna.find(&first).await.unwrap()["completed_at"].is_i64());
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    anna.ok("POST", &format!("/tasks/{parent}/complete"), today.clone())
        .await;
    assert!(anna.state().await["tasks"].as_array().unwrap().is_empty());
    let completed = anna.ok("GET", "/tasks/completed", Value::Null).await;
    assert_eq!(completed.as_array().unwrap().len(), 3);

    // Undo only reopens what was completed along with the parent.
    anna.ok("POST", &format!("/tasks/{parent}/reopen"), Value::Null)
        .await;
    assert!(anna.find(&first).await.unwrap()["completed_at"].is_i64());
    assert!(anna.find(&second).await.unwrap()["completed_at"].is_null());

    // Recurring tasks move on, with a fresh set of subtasks.
    let rule = json!({ "due_date": "2026-01-01", "recurrence": "FREQ=DAILY" });
    anna.ok("PATCH", &format!("/tasks/{parent}"), rule).await;
    anna.ok("POST", &format!("/tasks/{parent}/complete"), today)
        .await;
    let found = anna.find(&parent).await.unwrap();
    assert_eq!(
        (&found["due_date"], &found["completed_at"]),
        (&json!("2026-01-06"), &Value::Null)
    );
    assert!(anna.find(&first).await.unwrap()["completed_at"].is_null());
}

#[tokio::test]
async fn nested_subtasks() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let today = json!({ "today": "2026-01-05" });
    let mut ids = vec![anna.task(json!({ "content": "0" })).await];
    for level in 1..=5 {
        let input = json!({ "content": level.to_string(), "parent_id": ids[level - 1] });
        ids.push(anna.task(input).await);
    }
    let path = |level: usize| format!("/tasks/{}", ids[level]);

    // Not too deep, also when moving, and never in circles.
    let below = |id: &str| json!({ "content": "x", "parent_id": id });
    anna.err("POST", "/tasks", below(&ids[5]), 400).await;
    let loose = anna.task(json!({ "content": "Loose" })).await;
    let child = anna.task(below(&loose)).await;
    let loose_path = format!("/tasks/{loose}");
    anna.err("PATCH", &loose_path, below(&ids[4]), 400).await;
    anna.ok("PATCH", &loose_path, below(&ids[3])).await;
    for inside in [&loose, &child] {
        anna.err("PATCH", &loose_path, below(inside), 400).await;
    }
    anna.err("PATCH", &path(0), below(&ids[2]), 400).await;

    // Everything moves along.
    let input = json!({ "project_id": project });
    anna.ok("PATCH", &path(0), input).await;
    let tasks = anna.state().await["tasks"].as_array().unwrap().clone();
    assert!(
        tasks.len() == 8
            && tasks
                .iter()
                .all(|task| task["project_id"] == json!(project))
    );

    // What is below a completed subtask stays available under an open task.
    let complete = |level| format!("{}/complete", path(level));
    let reopen = |level| format!("{}/reopen", path(level));
    anna.ok("POST", &complete(2), today.clone()).await;
    let done = async |anna: &mut common::Client<'_>| {
        let state = anna.state().await;
        let tasks = state["tasks"].as_array().unwrap().iter();
        let done = tasks.filter(|task| task["completed_at"].is_i64()).count();
        (state["tasks"].as_array().unwrap().len(), done)
    };
    assert_eq!(done(&mut anna).await, (8, 6));
    // Reopening one at the bottom opens the path to it.
    anna.ok("POST", &reopen(5), Value::Null).await;
    assert_eq!(done(&mut anna).await, (8, 2));
    anna.ok("POST", &complete(0), today.clone()).await;
    assert_eq!(done(&mut anna).await, (0, 0));
    anna.ok("POST", &reopen(0), Value::Null).await;
    assert_eq!(done(&mut anna).await, (8, 2));

    // The trash has all of it.
    let comments = format!("{}/comments", path(5));
    anna.ok("POST", &comments, json!({ "content": "Deep" }))
        .await;
    anna.ok("DELETE", &path(0), Value::Null).await;
    assert_eq!(done(&mut anna).await, (0, 0));
    let trash = anna.ok("GET", "/trash", Value::Null).await;
    assert_eq!(trash[0]["tasks"].as_array().unwrap().len(), 8);
    anna.ok("POST", &format!("{}/restore", path(0)), Value::Null)
        .await;
    assert_eq!(done(&mut anna).await, (8, 2));
    for level in 1..=5 {
        let task = anna.find(&ids[level]).await.unwrap();
        assert_eq!(task["parent_id"], json!(ids[level - 1]));
    }
    let found = anna.ok("GET", &comments, Value::Null).await;
    assert_eq!(found[0]["content"], "Deep");

    // Repeating starts over at every level.
    let rule = json!({ "due_date": "2026-01-05", "recurrence": "FREQ=DAILY" });
    anna.ok("PATCH", &path(0), rule).await;
    anna.ok("POST", &complete(0), today).await;
    assert_eq!(done(&mut anna).await, (8, 0));
}

#[tokio::test]
async fn sections_and_moving() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let section = id(&anna
        .ok(
            "POST",
            &format!("/projects/{project}/sections"),
            json!({ "name": "Doing" }),
        )
        .await);
    let task = anna.task(json!({ "content": "Paint" })).await;
    let child = anna
        .task(json!({ "content": "Buy paint", "parent_id": task }))
        .await;
    let other = anna
        .task(json!({ "content": "Clean", "project_id": project, "section_id": section }))
        .await;

    let order = json!({ "ids": [task, "gone", other],
        "target": { "task_id": task, "project_id": project, "section_id": section } });
    anna.ok("POST", "/tasks/reorder", order).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["section_id"], json!(section));
    assert_eq!(
        anna.find(&child).await.unwrap()["project_id"],
        json!(project)
    );
    assert!(found["position"].as_i64() < anna.find(&other).await.unwrap()["position"].as_i64());

    // Moving a subtask out of its project detaches it.
    let inbox = id(&anna.state().await["projects"][0]);
    anna.ok(
        "PATCH",
        &format!("/tasks/{child}"),
        json!({ "project_id": inbox }),
    )
    .await;
    assert_eq!(anna.find(&child).await.unwrap()["parent_id"], Value::Null);

    anna.ok("DELETE", &format!("/sections/{section}"), Value::Null)
        .await;
    assert!(anna.find(&task).await.is_none());
    anna.err("DELETE", &format!("/projects/{inbox}"), Value::Null, 400)
        .await;
    anna.ok("DELETE", &format!("/projects/{project}"), Value::Null)
        .await;
    assert_eq!(anna.state().await["projects"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn sharing() {
    let server = server_with(|config| config.open_signup = true).await;
    let mut anna = server.register("anna", None).await;
    let mut bob = server.register("bob", None).await;
    let mut eve = server.register("eve", None).await;
    let bob_id = id(&bob.state().await["user"]);
    let project = anna.project("House").await;
    let path = format!("/projects/{project}");
    let task = anna
        .task(json!({ "content": "Paint", "project_id": project }))
        .await;
    let task_path = format!("/tasks/{task}");

    // Outsiders can't see, touch or be assigned anything.
    bob.err("PATCH", &task_path, json!({ "content": "x" }), 404)
        .await;
    bob.err(
        "POST",
        "/tasks",
        json!({ "content": "x", "project_id": project }),
        404,
    )
    .await;
    bob.err("GET", &format!("{task_path}/comments"), Value::Null, 404)
        .await;
    bob.err(
        "POST",
        &format!("{task_path}/complete"),
        json!({ "today": "2026-01-01" }),
        404,
    )
    .await;
    bob.err("POST", "/tasks/reorder", json!({ "ids": [task] }), 404)
        .await;
    bob.err(
        "POST",
        &format!("{path}/sections"),
        json!({ "name": "x" }),
        404,
    )
    .await;
    bob.err("PATCH", &path, json!({ "favorite": true }), 404)
        .await;
    bob.err("DELETE", &path, Value::Null, 404).await;
    bob.err(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "bob@example.com" }),
        404,
    )
    .await;
    anna.err("PATCH", &task_path, json!({ "assignee_id": bob_id }), 400)
        .await;

    anna.err(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "no@example.com" }),
        400,
    )
    .await;
    anna.ok(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "bob@example.com" }),
    )
    .await;
    anna.ok("PATCH", &task_path, json!({ "assignee_id": bob_id }))
        .await;
    assert_eq!(bob.find(&task).await.unwrap()["assignee_id"], json!(bob_id));
    assert_eq!(
        bob.state().await["members"][&project]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Members work on tasks, but the project itself is up to its owner.
    let comment = id(&bob
        .ok(
            "POST",
            &format!("{task_path}/comments"),
            json!({ "content": "On it" }),
        )
        .await);
    assert_eq!(anna.find(&task).await.unwrap()["comment_count"], 1);
    anna.err("DELETE", &format!("/comments/{comment}"), Value::Null, 404)
        .await;
    // Only your own can be changed.
    let (path_to, edited) = (
        format!("/comments/{comment}"),
        json!({ "content": " Done " }),
    );
    anna.err("PATCH", &path_to, edited.clone(), 404).await;
    bob.err("PATCH", &path_to, json!({ "content": " " }), 400)
        .await;
    bob.ok("PATCH", &path_to, edited).await;
    let comments = format!("{task_path}/comments");
    assert_eq!(
        anna.ok("GET", &comments, Value::Null).await[0]["content"],
        "Done"
    );
    bob.err("PATCH", &path, json!({ "name": "Mine" }), 403)
        .await;
    bob.err("DELETE", &path, Value::Null, 403).await;
    bob.err("POST", &format!("{path}/invites"), Value::Null, 403)
        .await;
    bob.ok(
        "PATCH",
        &path,
        json!({ "favorite": true, "layout": "board" }),
    )
    .await;
    let projects = anna.state().await["projects"].clone();
    assert_eq!(projects[1]["favorite"], false);

    // Moving a task to a private project drops the assignee.
    let private = anna.project("Private").await;
    let moved = anna
        .ok("PATCH", &task_path, json!({ "project_id": private }))
        .await;
    assert_eq!(moved["assignee_id"], Value::Null);
    assert!(bob.find(&task).await.is_none());
    anna.ok(
        "PATCH",
        &task_path,
        json!({ "project_id": project, "assignee_id": bob_id }),
    )
    .await;

    // Invite links let others join, once.
    let invite = token(
        &anna
            .ok("POST", &format!("{path}/invites"), Value::Null)
            .await,
    );
    assert_eq!(
        eve.ok("GET", &format!("/invites/{invite}"), Value::Null)
            .await["project"],
        "House"
    );
    eve.ok("POST", &format!("/invites/{invite}/accept"), Value::Null)
        .await;
    assert!(eve.find(&task).await.is_some());
    eve.err(
        "POST",
        &format!("/invites/{invite}/accept"),
        Value::Null,
        404,
    )
    .await;

    // Leaving unassigns.
    bob.ok("DELETE", &format!("{path}/members/{bob_id}"), Value::Null)
        .await;
    assert!(bob.find(&task).await.is_none());
    assert_eq!(anna.find(&task).await.unwrap()["assignee_id"], Value::Null);
}

#[tokio::test]
async fn project_links_by_members_do_not_grant_accounts() {
    let server = server().await;
    let mut admin = server.register("anna", None).await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;

    let project = bob.project("Bobs").await;
    let link = token(
        &bob.ok("POST", &format!("/projects/{project}/invites"), Value::Null)
            .await,
    );
    server
        .client()
        .err(
            "POST",
            "/auth/register",
            registration("carl", Some(&link)),
            403,
        )
        .await;

    // One by an admin does, and adds the new user to the project.
    let project = admin.project("Annas").await;
    let link = token(
        &admin
            .ok("POST", &format!("/projects/{project}/invites"), Value::Null)
            .await,
    );
    let mut carl = server.register("carl", Some(&link)).await;
    assert_eq!(carl.state().await["projects"][1]["name"], "Annas");
}

#[tokio::test]
async fn invites_with_a_limit_and_expiry() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
    let day = 86_400_000;
    for wrong in [
        json!({ "max_uses": 0 }),
        json!({ "max_uses": 1001 }),
        json!({ "expires_at": now - 1 }),
        json!({ "expires_at": now + 400 * day }),
    ] {
        anna.err("POST", "/invites", wrong, 400).await;
    }

    // For accounts.
    let input = json!({ "max_uses": 2, "expires_at": now + 30 * day });
    let link = token(&anna.ok("POST", "/invites", input).await);
    let mut bob = server.register("bob", Some(&link)).await;
    let open = anna.ok("GET", "/invites", Value::Null).await;
    assert_eq!(
        (&open[0]["uses"], &open[0]["max_uses"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(open[0]["expires_at"], now + 30 * day);
    bob.err("GET", "/invites", Value::Null, 403).await;
    let mut carl = server.register("carl", Some(&link)).await;
    let another = registration("dave", Some(&link));
    server
        .client()
        .err("POST", "/auth/register", another, 404)
        .await;
    assert_eq!(anna.ok("GET", "/invites", Value::Null).await, json!([]));

    // For a project. Members that open it again don't use it up.
    let project = anna.project("House").await;
    let path = format!("/projects/{project}/invites");
    let link = token(&anna.ok("POST", &path, json!({ "max_uses": 2 })).await);
    let accept = format!("/invites/{link}/accept");
    bob.ok("POST", &accept, Value::Null).await;
    bob.ok("POST", &accept, Value::Null).await;
    assert_eq!(anna.ok("GET", &path, Value::Null).await[0]["uses"], 1);
    bob.err("GET", &path, Value::Null, 403).await;
    anna.ok("DELETE", &format!("/invites/{link}"), Value::Null)
        .await;
    carl.err("POST", &accept, Value::Null, 404).await;

    // One that expires right away.
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_millis() as i64;
    let input = json!({ "max_uses": 5, "expires_at": now + 1_500 });
    let link = token(&anna.ok("POST", &path, input).await);
    tokio::time::sleep(std::time::Duration::from_millis(1_600)).await;
    let accept = format!("/invites/{link}/accept");
    carl.err("POST", &accept, Value::Null, 404).await;
}

#[tokio::test]
async fn refuses_cross_site_requests() {
    let server = server().await;
    let request = Request::post("/api/auth/logout")
        .header("sec-fetch-site", "cross-site")
        .body(Body::empty())
        .unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

/// Clients send changes again when they don't know whether they arrived.
#[tokio::test]
async fn changes_can_be_sent_twice() {
    let server = server_with(|config| config.open_signup = true).await;
    let mut anna = server.register("anna", None).await;
    let mut bob = server.register("bob", None).await;
    let new = || uuid::Uuid::now_v7().to_string();
    let (project, section, task, comment) = (new(), new(), new(), new());
    let at = 1_750_000_000_000_i64.max(chrono::Utc::now().timestamp_millis() - 86_400_000);

    for _ in 0..2 {
        let body = json!({ "id": project, "name": "House", "color": "teal", "layout": "list" });
        anna.ok("POST", "/projects", body).await;
        let path = format!("/projects/{project}/sections");
        anna.ok("POST", &path, json!({ "id": section, "name": "Doing" }))
            .await;
        let body = json!({ "id": task, "at": at, "content": "Paint", "project_id": project, "section_id": section });
        anna.ok("POST", "/tasks", body).await;
        let path = format!("/tasks/{task}/comments");
        anna.ok(
            "POST",
            &path,
            json!({ "id": comment, "at": at, "content": "Blue" }),
        )
        .await;
    }
    let state = anna.state().await;
    assert_eq!(state["projects"].as_array().unwrap().len(), 2);
    assert_eq!(state["sections"].as_array().unwrap().len(), 1);
    assert_eq!(state["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(state["tasks"][0]["comment_count"], 1);
    assert_eq!(state["tasks"][0]["created_at"], at);

    // Taken IDs reveal nothing to others.
    bob.err("POST", "/tasks", json!({ "id": task, "content": "x" }), 404)
        .await;
    let body = json!({ "id": project, "name": "x", "color": "teal", "layout": "list" });
    bob.err("POST", "/projects", body, 404).await;
    bob.err("POST", "/tasks", json!({ "id": "x", "content": "x" }), 400)
        .await;

    // Completing an occurrence twice doesn't skip the next one.
    let rule = json!({ "due_date": "2026-01-05", "recurrence": "FREQ=DAILY" });
    anna.ok("PATCH", &format!("/tasks/{task}"), rule).await;
    for _ in 0..2 {
        let body = json!({ "today": "2026-01-05", "due_date": "2026-01-05" });
        anna.ok("POST", &format!("/tasks/{task}/complete"), body)
            .await;
    }
    assert_eq!(anna.find(&task).await.unwrap()["due_date"], "2026-01-06");
}

#[tokio::test]
async fn late_changes_do_not_surprise() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let moved = anna.task(json!({ "content": "Moved" })).await;
    let other = anna
        .task(json!({ "content": "Other", "project_id": project }))
        .await;

    // Only the dragged task moves, not what has left the list since.
    let target = json!({ "task_id": moved, "project_id": project, "section_id": null });
    let elsewhere = anna.task(json!({ "content": "Elsewhere" })).await;
    let order = json!({ "ids": [elsewhere, moved, other], "target": target });
    anna.ok("POST", "/tasks/reorder", order).await;
    assert_eq!(
        anna.find(&moved).await.unwrap()["project_id"],
        json!(project)
    );
    assert_ne!(
        anna.find(&elsewhere).await.unwrap()["project_id"],
        json!(project)
    );

    // A new subtask brings back a parent that was completed in the meantime.
    let today = json!({ "today": "2026-01-05" });
    anna.ok("POST", &format!("/tasks/{moved}/complete"), today)
        .await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": moved }))
        .await;
    assert!(anna.find(&child).await.is_some() && anna.find(&moved).await.is_some());
}

#[tokio::test]
async fn statistics() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let count = async |anna: &mut Client<'_>| {
        let stats = anna.ok("GET", "/stats", Value::Null).await;
        assert_eq!(stats["total"], stats["recent"].as_array().unwrap().len());
        stats["total"].as_i64().unwrap()
    };
    let today = json!({ "today": "2026-01-05" });
    let project = anna.project("Home").await;
    let parent = anna
        .task(json!({ "content": "Parent", "project_id": project }))
        .await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": parent }))
        .await;
    let complete = format!("/tasks/{parent}/complete");
    let reopen = format!("/tasks/{parent}/reopen");

    // Counts once, also when sent twice, and not for its subtasks.
    anna.ok("POST", &complete, today.clone()).await;
    anna.ok("POST", &complete, today.clone()).await;
    assert_eq!(count(&mut anna).await, 1);
    // Reopening the subtask reopens the parent too.
    anna.ok("POST", &format!("/tasks/{child}/reopen"), Value::Null)
        .await;
    assert_eq!(count(&mut anna).await, 0);
    anna.ok("POST", &complete, today.clone()).await;
    anna.ok("POST", &reopen, Value::Null).await;
    anna.ok("POST", &reopen, Value::Null).await;
    assert_eq!(count(&mut anna).await, 0);

    // Every occurrence counts, and can be undone once.
    let rule = json!({ "due_date": "2026-01-04", "recurrence": "FREQ=DAILY" });
    anna.ok("PATCH", &format!("/tasks/{parent}"), rule).await;
    anna.ok("POST", &complete, today.clone()).await;
    anna.ok("POST", &complete, json!({ "today": "2026-01-06" }))
        .await;
    assert_eq!(count(&mut anna).await, 2);
    let undo = format!("{reopen}?due_date=2026-01-06");
    for _ in 0..2 {
        anna.ok("POST", &undo, Value::Null).await;
        assert_eq!(count(&mut anna).await, 1);
        let task = anna.find(&parent).await.unwrap();
        assert_eq!(task["due_date"], "2026-01-06");
    }

    // The export has everything, statistics survive deleting the project.
    anna.ok("POST", &format!("/tasks/{child}/complete"), today)
        .await;
    let comment = json!({ "content": "Hello" });
    anna.ok("POST", &format!("/tasks/{parent}/comments"), comment)
        .await;
    let export = anna.ok("GET", "/export", Value::Null).await;
    assert_eq!(export["tasks"].as_array().unwrap().len(), 2);
    assert_eq!(export["comments"][0]["content"], "Hello");
    anna.ok("DELETE", &format!("/projects/{project}"), Value::Null)
        .await;
    assert_eq!(count(&mut anna).await, 2);
    let stats = anna.ok("GET", "/stats", Value::Null).await;
    assert!(stats["recent"][0]["project_id"].is_null());

    // Others see their own.
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    assert_eq!(count(&mut ben).await, 0);
    let export = ben.ok("GET", "/export", Value::Null).await;
    assert!(export["comments"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn account_settings() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let set = |settings: Value| json!({ "settings": settings });
    anna.ok("PATCH", "/me", set(json!({ "goal": 3, "home": "inbox" })))
        .await;
    anna.ok("PATCH", "/me", set(json!({ "goal": 5 }))).await;
    anna.ok("PATCH", "/me", json!({ "name": "Annie" })).await;
    let user = &anna.state().await["user"];
    assert_eq!(user["settings"], json!({ "goal": 5, "home": "inbox" }));
    assert_eq!(user["name"], "Annie");
    // Views are combined, for a client that doesn't know the latest ones.
    let views = |views: Value| set(json!({ "views": views }));
    let by_label = json!({ "today": { "group": "label", "sort": "name" } });
    anna.ok("PATCH", "/me", views(by_label)).await;
    let changed = json!({ "today": { "group": "date" }, "label": {} });
    anna.ok("PATCH", "/me", views(changed.clone())).await;
    let settings = &anna.state().await["user"]["settings"];
    assert_eq!(settings["views"], changed);
    anna.ok(
        "PATCH",
        "/me",
        views(json!({ "label": { "sort": "name" } })),
    )
    .await;
    let settings = &anna.state().await["user"]["settings"];
    let both = json!({ "today": { "group": "date" }, "label": { "sort": "name" } });
    assert_eq!(settings["views"], both);
    assert_eq!(settings["goal"], 5);
    let large = set(json!({ "goal": "x".repeat(5000) }));
    anna.err("PATCH", "/me", large, 400).await;

    // Changing the email address takes the password, and has to be unique.
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    server.register("ben", invite["token"].as_str()).await;
    let email = |email: &str, password: &str| json!({ "email": email, "password": password });
    anna.err("POST", "/me/email", email("new@example.com", "wrong"), 400)
        .await;
    let taken = email("ben@example.com", "correct horse");
    anna.err("POST", "/me/email", taken, 400).await;
    let valid = email("New@example.com", "correct horse");
    anna.ok("POST", "/me/email", valid.clone()).await;
    assert_eq!(anna.state().await["user"]["email"], "new@example.com");

    // Signing out elsewhere keeps this session.
    let mut other = server.client();
    other.ok("POST", "/auth/login", valid).await;
    anna.ok("DELETE", "/me/sessions", Value::Null).await;
    anna.state().await;
    other.err("GET", "/state", Value::Null, 401).await;
}

#[tokio::test]
async fn sessions_can_be_seen_and_ended() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let mut phone = server.client();
    let login = json!({ "email": "anna@example.com", "password": "correct horse" });
    phone.ok("POST", "/auth/login", login).await;

    let sessions = anna.ok("GET", "/me/sessions", Value::Null).await;
    let sessions = sessions.as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert!(sessions[0]["current"] == true && sessions[1]["current"] == false);
    assert_eq!(sessions[1]["user_agent"], "test");
    assert!(sessions[1]["last_used_at"].as_i64() >= sessions[1]["created_at"].as_i64());
    // What is listed can't be used to sign in.
    let mut thief = server.client();
    thief.cookie = format!("session={}", id(&sessions[1]));
    thief.err("GET", "/state", Value::Null, 401).await;

    // Others can't end it.
    let path = format!("/me/sessions/{}", id(&sessions[1]));
    ben.ok("DELETE", &path, Value::Null).await;
    phone.state().await;
    anna.ok("DELETE", &path, Value::Null).await;
    phone.err("GET", "/state", Value::Null, 401).await;
    anna.state().await;
}

#[tokio::test]
async fn undo_delete() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let sections = format!("/projects/{project}/sections");
    let section = anna.ok("POST", &sections, json!({ "name": "A" })).await["id"].clone();
    let parent = anna
        .task(json!({ "content": "Parent", "project_id": project, "section_id": section, "labels": ["x"] }))
        .await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": parent }))
        .await;
    let comment = json!({ "content": "Hello" });
    anna.ok("POST", &format!("/tasks/{child}/comments"), comment)
        .await;
    let today = json!({ "today": "2026-01-05" });
    anna.ok("POST", &format!("/tasks/{child}/complete"), today)
        .await;
    let before = (anna.find(&parent).await, anna.find(&child).await);

    // Everything comes back as it was, also when asked twice.
    let (path, restore) = (
        format!("/tasks/{parent}"),
        format!("/tasks/{parent}/restore"),
    );
    anna.ok("DELETE", &path, Value::Null).await;
    assert!(anna.find(&parent).await.is_none() && anna.find(&child).await.is_none());
    for _ in 0..2 {
        anna.ok("POST", &restore, Value::Null).await;
        assert_eq!((anna.find(&parent).await, anna.find(&child).await), before);
    }
    let comments = anna
        .ok("GET", &format!("/tasks/{child}/comments"), Value::Null)
        .await;
    assert_eq!(comments[0]["content"], "Hello");
    // Statistics still know which task it was.
    anna.ok("POST", &format!("/tasks/{child}/reopen"), Value::Null)
        .await;
    assert_eq!(anna.ok("GET", "/stats", Value::Null).await["total"], 0);

    // Others can't restore it, and the section may be gone.
    anna.ok("DELETE", &path, Value::Null).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let (status, _) = ben.call("POST", &restore, Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let section = section.as_str().unwrap();
    anna.ok("DELETE", &format!("/sections/{section}"), Value::Null)
        .await;
    anna.ok("POST", &restore, Value::Null).await;
    assert!(anna.find(&parent).await.unwrap()["section_id"].is_null());
}

#[tokio::test]
async fn labels() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let link = json!({ "max_uses": 1 });
    let link = token(
        &anna
            .ok("POST", &format!("/projects/{project}/invites"), link)
            .await,
    );
    let mut ben = server.register("ben", Some(&link)).await;
    let own = anna
        .task(json!({ "content": "Own", "labels": ["work", "job"] }))
        .await;
    let shared = anna
        .task(json!({ "content": "Shared", "project_id": project, "labels": ["work"] }))
        .await;
    let bens = ben
        .task(json!({ "content": "Ben's", "labels": ["work"] }))
        .await;

    // Settings are personal, also for labels without tasks.
    let input = json!({ "name": "@to do", "color": "red", "favorite": true });
    anna.ok("PUT", "/labels", input).await;
    let expected = json!([{ "name": "to-do", "color": "red", "favorite": true }]);
    assert_eq!(anna.state().await["labels"], expected);
    assert_eq!(ben.state().await["labels"], json!([]));
    let wrong = json!({ "name": " ", "color": "red", "favorite": true });
    anna.err("PUT", "/labels", wrong, 400).await;

    // Renaming to one that exists joins them. Sent twice, as clients may.
    let input = json!({ "name": "job", "previous": "work", "color": "blue", "favorite": false });
    for _ in 0..2 {
        anna.ok("PUT", "/labels", input.clone()).await;
        assert_eq!(anna.find(&own).await.unwrap()["labels"], json!(["job"]));
        assert_eq!(ben.find(&shared).await.unwrap()["labels"], json!(["job"]));
        assert_eq!(ben.find(&bens).await.unwrap()["labels"], json!(["work"]));
    }

    let job = json!({ "name": "job" });
    anna.ok("DELETE", "/labels", job).await;
    assert_eq!(anna.find(&own).await.unwrap()["labels"], json!([]));
    assert_eq!(anna.state().await["labels"], expected);
}

#[tokio::test]
async fn trash() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let project = anna.project("Home").await;
    let sections = format!("/projects/{project}/sections");
    let section = anna.ok("POST", &sections, json!({ "name": "A" })).await["id"].clone();
    let task = anna.task(json!({ "content": "Alone" })).await;
    let parent = anna
        .task(json!({ "content": "Parent", "project_id": project, "section_id": section }))
        .await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": parent }))
        .await;

    // Tasks in a deleted section end up there as well.
    anna.ok("DELETE", &format!("/tasks/{task}"), Value::Null)
        .await;
    let section = format!("/sections/{}", section.as_str().unwrap());
    anna.ok("DELETE", &section, Value::Null).await;
    let trash = anna.ok("GET", "/trash", Value::Null).await;
    assert_eq!(trash.as_array().unwrap().len(), 2);
    let entry = trash
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *parent);
    assert_eq!(entry.unwrap()["tasks"][1]["id"], *child);

    // Others see nothing and can't touch it.
    assert_eq!(ben.ok("GET", "/trash", Value::Null).await, json!([]));
    ben.ok("DELETE", "/trash", Value::Null).await;
    ben.ok("DELETE", &format!("/trash/{task}"), Value::Null)
        .await;
    let restore = |id: &str| format!("/tasks/{id}/restore");
    anna.ok("POST", &restore(&parent), Value::Null).await;
    assert!(anna.find(&child).await.is_some());

    anna.ok("DELETE", &format!("/trash/{task}"), Value::Null)
        .await;
    anna.err("POST", &restore(&task), Value::Null, 404).await;
    anna.ok("DELETE", &format!("/tasks/{parent}"), Value::Null)
        .await;
    anna.ok("DELETE", "/trash", Value::Null).await;
    assert_eq!(anna.ok("GET", "/trash", Value::Null).await, json!([]));
}

#[tokio::test]
async fn calendar() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let fetch = async |path: &str| {
        let request = Request::get(path).body(Body::empty()).unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        (status, String::from_utf8(body.to_vec()).unwrap())
    };
    let path = async |anna: &mut Client<'_>| {
        let created = anna.ok("POST", "/me/calendar", Value::Null).await;
        created["path"].as_str().unwrap().to_owned()
    };
    anna.task(json!({ "content": "Dentist, 9", "due_date": "2026-01-05", "due_time": "09:00" }))
        .await;
    let rent = json!({ "content": "Rent", "due_date": "2026-01-31", "recurrence": "FREQ=MONTHLY" });
    anna.task(rent).await;
    anna.task(json!({ "content": "Someday" })).await;

    let first = path(&mut anna).await;
    let (status, feed) = fetch(&first).await;
    assert_eq!(status, StatusCode::OK);
    assert!(feed.contains("SUMMARY:Dentist\\, 9\r\n"));
    assert!(feed.contains("DTSTART:20260105T090000\r\n"));
    assert!(feed.contains("DTSTART;VALUE=DATE:20260131\r\n"));
    assert!(feed.contains("RRULE:FREQ=MONTHLY;INTERVAL=1;BYMONTHDAY=28,29,30,31;BYSETPOS=-1\r\n"));
    assert!(!feed.contains("Someday"));

    // A new address replaces the previous one, and it can be turned off.
    let second = path(&mut anna).await;
    assert_eq!(fetch(&first).await.0, StatusCode::NOT_FOUND);
    assert_eq!(fetch(&second).await.0, StatusCode::OK);
    anna.ok("DELETE", "/me/calendar", Value::Null).await;
    assert_eq!(fetch(&second).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn import() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = |content: &str, extra: Value| {
        let mut item = json!({ "task": { "content": content }, "comments": [] });
        let extra = extra.as_object().unwrap().clone();
        item.as_object_mut().unwrap().extend(extra);
        item
    };
    let project = |inbox: bool, tasks: Value| {
        json!({
            "id": uuid::Uuid::now_v7().to_string(), "inbox": inbox, "name": "Home", "color": "teal",
            "layout": "board", "archived": false, "sections": ["A", "B"], "tasks": tasks,
        })
    };
    let done = 1_767_225_600_000_i64;
    let tasks = json!([
        task(
            "Parent",
            json!({ "section": 1, "comments": [{ "content": "Hello", "at": done }] })
        ),
        task("Child", json!({ "parent": 0 })),
        task("Done", json!({ "completed_at": done })),
    ]);
    let input = json!({ "projects": [project(false, tasks.clone()), project(true, tasks)] });

    // Sending it again changes nothing.
    for _ in 0..2 {
        anna.ok("POST", "/import", input.clone()).await;
        let state = anna.ok("GET", "/state", Value::Null).await;
        assert_eq!(state["projects"].as_array().unwrap().len(), 2);
        assert_eq!(state["sections"].as_array().unwrap().len(), 4);
        let tasks = state["tasks"].as_array().unwrap();
        assert_eq!(tasks.len(), 4);
        for child in tasks.iter().filter(|task| task["content"] == "Child") {
            let parent = tasks.iter().find(|task| task["id"] == child["parent_id"]);
            let parent = parent.unwrap();
            assert_eq!(parent["content"], "Parent");
            assert_eq!(parent["section_id"], child["section_id"]);
            assert_eq!(parent["comment_count"], 1);
        }
        assert_eq!(anna.ok("GET", "/stats", Value::Null).await["total"], 2);
    }

    // A problem anywhere means that nothing is imported.
    for bad in [
        task("", json!({})),
        task("x", json!({ "parent": 7 })),
        task("x", json!({ "section": 2 })),
    ] {
        let input = json!({ "projects": [project(false, json!([task("ok", json!({})), bad]))] });
        let (status, _) = anna.call("POST", "/import", input).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let state = anna.ok("GET", "/state", Value::Null).await;
    assert_eq!(state["projects"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn takes_back_reopening() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let trip = anna.task(json!({ "content": "Trip" })).await;
    let input = json!({ "content": "Water plants", "parent_id": trip, "due_date": "2026-01-05", "recurrence": "FREQ=DAILY" });
    let plants = anna.task(input).await;
    let complete = format!("/tasks/{trip}/complete");
    let input = json!({ "today": "2026-01-05", "at": 1_767_600_000_000_i64 });
    anna.ok("POST", &complete, input).await;
    let mut done = async |id: &str| {
        let task = anna.ok("GET", &format!("/tasks/{id}"), Value::Null).await;
        (task["completed_at"].clone(), task["due_date"].clone())
    };
    let before = (done(&trip).await, done(&plants).await);
    assert_eq!(
        before.1,
        (json!(1_767_600_000_000_i64), json!("2026-01-05"))
    );

    // This would otherwise move on to the next day.
    let path = format!("/tasks/{plants}/reopen");
    anna.ok("POST", &path, json!({})).await;
    let again = json!({ "today": "2026-01-06", "due_date": "2026-01-05", "at": 1_767_600_000_000_i64, "again": true });
    let path = format!("/tasks/{plants}/complete");
    anna.ok("POST", &path, again.clone()).await;
    anna.ok("POST", &complete, again).await;
    let mut done = async |id: &str| {
        let task = anna.ok("GET", &format!("/tasks/{id}"), Value::Null).await;
        (task["completed_at"].clone(), task["due_date"].clone())
    };
    assert_eq!((done(&trip).await, done(&plants).await), before);
}

#[tokio::test]
async fn completed_tasks_and_comments() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let milk = anna.task(json!({ "content": "Buy 100% milk" })).await;
    let eggs = anna.task(json!({ "content": "Buy eggs" })).await;
    let open = anna.task(json!({ "content": "Open" })).await;
    for id in [&milk, &open] {
        anna.ok(
            "POST",
            &format!("/tasks/{id}/comments"),
            json!({ "content": "Hi" }),
        )
        .await;
    }
    for id in [&milk, &eggs] {
        anna.ok(
            "POST",
            &format!("/tasks/{id}/complete"),
            json!({ "today": "2030-01-01" }),
        )
        .await;
    }
    let list = anna
        .ok("GET", "/tasks/completed?search=0%25%20MILK", Value::Null)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    let list = anna
        .ok("GET", "/tasks/completed?search=%25", Value::Null)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1, "not a wildcard");
    let list = anna
        .ok("GET", "/tasks/completed?limit=1", Value::Null)
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);

    let task = anna.ok("GET", &format!("/tasks/{milk}"), Value::Null).await;
    assert_eq!(task["content"], "Buy 100% milk");
    ben.err("GET", &format!("/tasks/{milk}"), Value::Null, 404)
        .await;

    // Those of completed tasks are left out.
    let comments = anna.ok("GET", "/comments", Value::Null).await;
    assert_eq!(comments.as_object().unwrap().len(), 1);
    assert_eq!(comments[&open][0]["content"], "Hi");
    assert_eq!(comments[&open][0]["user_name"], "anna");
    assert_eq!(ben.ok("GET", "/comments", Value::Null).await, json!({}));
}

#[tokio::test]
async fn undoing_an_occurrence_keeps_the_progress() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let week = anna
        .task(json!({ "content": "Clean", "due_date": "2030-01-01", "recurrence": "FREQ=DAILY" }))
        .await;
    let done = anna
        .task(json!({ "content": "Kitchen", "parent_id": week }))
        .await;
    let other = anna
        .task(json!({ "content": "Hall", "parent_id": week }))
        .await;
    let stranger = anna.task(json!({ "content": "Unrelated" })).await;
    let complete = json!({ "today": "2030-01-01", "due_date": "2030-01-01" });
    anna.ok(
        "POST",
        &format!("/tasks/{done}/complete"),
        json!({ "today": "2030-01-01" }),
    )
    .await;
    anna.ok("POST", &format!("/tasks/{week}/complete"), complete)
        .await;
    let body = json!({ "done": [
        { "id": done, "completed_at": 1_700_000_000_000_i64 },
        { "id": stranger, "completed_at": 1_700_000_000_000_i64 },
    ] });
    let undo = format!("/tasks/{week}/reopen?due_date=2030-01-01");
    for _ in 0..2 {
        anna.ok("POST", &undo, body.clone()).await;
    }
    for (id, completed) in [
        (&week, false),
        (&done, true),
        (&other, false),
        (&stranger, false),
    ] {
        let task = anna.ok("GET", &format!("/tasks/{id}"), Value::Null).await;
        assert_eq!(
            !task["completed_at"].is_null(),
            completed,
            "{}",
            task["content"]
        );
    }
}

#[tokio::test]
async fn statistics_of_the_last_days() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    for days in [0, 1, 5] {
        let task = anna.task(json!({ "content": "Water plants" })).await;
        let done = json!({ "today": "2026-01-05", "at": now - days * 24 * 60 * 60 * 1000 });
        anna.ok("POST", &format!("/tasks/{task}/complete"), done)
            .await;
    }
    for (path, expected) in [("/stats", 3), ("/stats?days=2", 2), ("/stats?days=-9", 1)] {
        let stats = anna.ok("GET", path, Value::Null).await;
        assert_eq!(stats["recent"].as_array().unwrap().len(), expected);
        assert_eq!(stats["total"], 3);
    }
}
