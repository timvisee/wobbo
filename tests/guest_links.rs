//! What people without an account can do with a link, and mostly what they can't.

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Client, Server, server, token};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use std::time::Duration;
use tower::ServiceExt;

const NONE: Value = Value::Null;

struct Setup<'a> {
    anna: Client<'a>,
    project: String,
}

impl Setup<'_> {
    /// Create a link that allows these. Returns its ID and the path for guests.
    async fn link(&mut self, can: &[&str], more: Value) -> (String, String) {
        let mut body = json!({ "name": "For the neighbors" });
        for what in can {
            body[*what] = json!(true);
        }
        for (key, value) in more.as_object().into_iter().flatten() {
            body[key] = value.clone();
        }
        let path = format!("/projects/{}/links", self.project);
        let link = self.anna.ok("POST", &path, body).await;
        (common::id(&link), format!("/shared/{}", token(&link)))
    }

    async fn add(&mut self, content: &str, more: Value) -> String {
        let mut body = json!({ "content": content, "project_id": self.project });
        for (key, value) in more.as_object().into_iter().flatten() {
            body[key] = value.clone();
        }
        self.anna.task(body).await
    }
}

async fn setup(server: &Server) -> Setup<'_> {
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Groceries").await;
    Setup { anna, project }
}

fn names(view: &Value) -> Vec<&str> {
    let tasks = view["tasks"].as_array().unwrap().iter();
    tasks.map(|t| t["content"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn each_permission_is_enforced() {
    let server = server().await;
    let mut home = setup(&server).await;
    let task = home.add("Milk", NONE).await;
    let all = [
        ("view", "GET", String::new(), NONE),
        (
            "add",
            "POST",
            "/tasks".to_owned(),
            json!({ "content": "Bread" }),
        ),
        (
            "change",
            "PATCH",
            format!("/tasks/{task}"),
            json!({ "content": "Oat milk" }),
        ),
        (
            "complete",
            "POST",
            format!("/tasks/{task}/complete"),
            json!({}),
        ),
        (
            "complete",
            "POST",
            format!("/tasks/{task}/reopen"),
            json!({}),
        ),
        (
            "clear",
            "POST",
            "/tasks/clear".to_owned(),
            json!({ "ids": [task] }),
        ),
    ];
    for can in [
        vec!["view"],
        vec!["add"],
        vec!["view", "add"],
        vec!["view", "change"],
        vec!["view", "complete"],
        vec!["view", "clear"],
        vec!["view", "add", "change", "complete", "clear"],
    ] {
        let (_, path) = home.link(&can, NONE).await;
        let mut guest = server.client();
        for (what, method, end, body) in &all {
            let path = format!("{path}{end}");
            if can.contains(what) {
                guest.ok(method, &path, body.clone()).await;
            } else if *what == "view" {
                // The page itself opens, but it has nothing on it.
                let view = guest.ok(method, &path, NONE).await;
                assert_eq!(view["tasks"], json!([]));
            } else {
                guest.err(method, &path, body.clone(), 403).await;
            }
        }
    }
}

#[tokio::test]
async fn combinations_that_make_no_sense_are_refused() {
    let server = server().await;
    let mut home = setup(&server).await;
    let path = format!("/projects/{}/links", home.project);
    for body in [
        json!({}),
        json!({ "name": "" , "view": true }),
        json!({ "change": true }),
        json!({ "add": true, "complete": true }),
        json!({ "add": true, "clear": true }),
        json!({ "view": true, "clear": true, "done": false }),
        json!({ "view": true, "password": "abc" }),
        json!({ "view": true, "expires_at": 1000 }),
        json!({ "view": true, "delete": true }),
    ] {
        let (status, _) = home.anna.call("POST", &path, body).await;
        assert!(status.is_client_error());
    }
    // Neither can that be reached in steps.
    let (id, _) = home.link(&["view", "change"], NONE).await;
    let path = format!("/links/{id}");
    home.anna
        .err("PATCH", &path, json!({ "view": false }), 400)
        .await;
}

#[tokio::test]
async fn only_what_is_checked_off_can_be_deleted() {
    let server = server().await;
    let mut home = setup(&server).await;
    let milk = home.add("Milk", NONE).await;
    let bread = home.add("Bread", NONE).await;
    let other = (home.anna)
        .task(json!({ "content": "In another project" }))
        .await;
    let today = json!({ "today": "2026-01-07" });
    for id in [&milk, &other] {
        let path = format!("/tasks/{id}/complete");
        home.anna.ok("POST", &path, today.clone()).await;
    }
    let (_, path) = home.link(&["view", "clear"], NONE).await;
    let mut guest = server.client();
    let clear = format!("{path}/tasks/clear");
    let body = json!({ "ids": [milk, bread, other, "nonsense"], "by": "Sam" });
    for _ in 0..2 {
        guest.ok("POST", &clear, body.clone()).await;
        assert_eq!(names(&guest.ok("GET", &path, NONE).await), ["Bread"]);
    }
    let trash = home.anna.ok("GET", "/trash", NONE).await;
    assert_eq!(trash.as_array().unwrap().len(), 1);
    assert_eq!(trash[0]["tasks"][0]["content"], "Milk");
    let path = format!("/tasks/{other}");
    assert_eq!(home.anna.ok("GET", &path, NONE).await["id"], other);
}

#[tokio::test]
async fn what_is_checked_off_can_be_left_out() {
    let server = server().await;
    let mut home = setup(&server).await;
    let milk = home.add("Milk", NONE).await;
    home.add("Bread", NONE).await;
    let more = json!({ "done": false });
    let (id, path) = home.link(&["view", "complete"], more).await;
    let mut guest = server.client();
    let task = format!("{path}/tasks/{milk}");
    guest
        .ok("POST", &format!("{task}/complete"), json!({}))
        .await;
    let view = guest.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Bread"]);
    assert_eq!(view["can"]["done"], false);
    // A mistake can still be undone right away.
    guest.ok("POST", &format!("{task}/reopen"), json!({})).await;
    assert_eq!(
        names(&guest.ok("GET", &path, NONE).await),
        ["Milk", "Bread"]
    );
    guest
        .ok("POST", &format!("{task}/complete"), json!({}))
        .await;
    let link = format!("/links/{id}");
    home.anna.ok("PATCH", &link, json!({ "done": true })).await;
    assert_eq!(names(&guest.ok("GET", &path, NONE).await).len(), 2);
}

#[tokio::test]
async fn people_with_an_account_are_recognized() {
    let server = server().await;
    let mut home = setup(&server).await;
    let milk = home.add("Milk", NONE).await;
    let token = token(&home.anna.ok("POST", "/invites", NONE).await);
    let mut ben = server.register("ben", Some(&token)).await;
    let me = ben.ok("GET", "/state", NONE).await["user"].clone();
    let ben_id = me["id"].as_str().unwrap().to_owned();
    let (_, path) = home.link(&["view", "add", "complete"], NONE).await;

    let view = ben.ok("GET", &path, NONE).await;
    assert_eq!(view["user"], json!({ "id": ben_id, "name": me["name"] }));
    let nobody = server.client().ok("GET", &path, NONE).await;
    assert_eq!(nobody["user"], NONE);

    // Only when asked for.
    let tasks = format!("{path}/tasks");
    let complete = format!("{path}/tasks/{milk}/complete");
    let add = |name: &str| json!({ "content": name, "guest_name": "B" });
    ben.ok("POST", &tasks, add("As a guest")).await;
    ben.user = Some(ben_id.clone());
    ben.ok("POST", &tasks, add("As Ben")).await;
    ben.ok("POST", &complete, json!({})).await;
    // The link decides on what is possible, also for them.
    let change = format!("{path}/tasks/{milk}");
    let (status, _) = ben.call("PATCH", &change, json!({ "priority": 1 })).await;
    assert_eq!(status, 403);
    // Nobody can pretend to be someone else.
    let mut other = server.client();
    other.user = Some(ben_id.clone());
    other.ok("POST", &tasks, add("Not Ben")).await;

    let state = home.anna.ok("GET", "/state", NONE).await;
    let author = |name: &str| {
        let tasks = state["tasks"].as_array().unwrap();
        let task = tasks.iter().find(|t| t["content"] == name).unwrap();
        (task["created_by"].clone(), task["guest_name"].clone())
    };
    assert_eq!(author("As a guest"), (NONE, json!("B")));
    assert_eq!(author("As Ben"), (json!(ben_id), me["name"].clone()));
    assert_eq!(author("Not Ben"), (NONE, json!("B")));
    let activity = format!("/tasks/{milk}/activity");
    let activity = home.anna.ok("GET", &activity, NONE).await.to_string();
    assert!(activity.contains(&ben_id), "{activity}");
}

#[tokio::test]
async fn a_drop_box_reveals_nothing() {
    let server = server().await;
    let mut home = setup(&server).await;
    let parent = home.add("Secret plan", NONE).await;
    let sections = format!("/projects/{}/sections", home.project);
    let section = common::id(
        &home
            .anna
            .ok("POST", &sections, json!({ "name": "Hidden" }))
            .await,
    );
    let (_, path) = home.link(&["add"], NONE).await;
    let mut guest = server.client();
    let add = format!("{path}/tasks");
    let id = uuid::Uuid::new_v4().to_string();
    guest
        .ok(
            "POST",
            &add,
            json!({ "id": id, "content": "Fix the fence", "guest_name": "Sam" }),
        )
        .await;
    let view = guest.ok("GET", &path, NONE).await;
    let text = view.to_string();
    for secret in [
        "Groceries",
        "Secret",
        "Hidden",
        "fence",
        "anna",
        &parent,
        &section,
        &home.project,
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    assert_eq!(view["title"], "For the neighbors");
    // What exists can't be found by trying either, not even what they added.
    for body in [
        json!({ "content": "a", "parent_id": parent }),
        json!({ "content": "a", "section_id": section }),
    ] {
        guest.err("POST", &add, body, 403).await;
    }
    let known = guest
        .call("POST", &add, json!({ "id": parent, "content": "a" }))
        .await;
    let again = guest
        .call("POST", &add, json!({ "id": id, "content": "a" }))
        .await;
    assert_eq!(known, again);
    for id in [&parent, &id] {
        guest
            .err(
                "PATCH",
                &format!("{path}/tasks/{id}"),
                json!({ "content": "a" }),
                403,
            )
            .await;
    }
    let added = home.anna.find(&id).await.unwrap();
    assert_eq!(added["content"], "Fix the fence");
    assert_eq!(added["guest_name"], "Sam");
    assert_eq!(added["created_by"], NONE);
}

#[tokio::test]
async fn guests_see_only_the_tasks_of_the_project() {
    let server = server().await;
    let mut home = setup(&server).await;
    let me = home.anna.state().await["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let milk = home
        .add(
            "Milk",
            json!({ "description": "Two", "assignee_id": me, "labels": ["shop"] }),
        )
        .await;
    home.anna
        .ok(
            "POST",
            &format!("/tasks/{milk}/comments"),
            json!({ "content": "Private remark" }),
        )
        .await;
    let elsewhere = home.anna.project("Surprise party").await;
    let party = home
        .anna
        .task(json!({ "content": "Buy a gift", "project_id": elsewhere }))
        .await;
    let sections = format!("/projects/{elsewhere}/sections");
    let section = common::id(
        &home
            .anna
            .ok("POST", &sections, json!({ "name": "Guests" }))
            .await,
    );

    let (_, path) = home
        .link(&["view", "add", "change", "complete"], NONE)
        .await;
    let mut guest = server.client();
    let view = guest.ok("GET", &path, NONE).await;
    let text = view.to_string();
    assert_eq!(names(&view), ["Milk"]);
    assert_eq!(view["title"], "Groceries");
    for secret in [
        "anna",
        "example.com",
        &me,
        "remark",
        "comment",
        "Surprise",
        "gift",
        &elsewhere,
        "assignee",
        "neighbors",
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
    // Neither can they reach further.
    for (method, end, body) in [
        (
            "PATCH",
            format!("/tasks/{party}"),
            json!({ "content": "a" }),
        ),
        ("POST", format!("/tasks/{party}/complete"), json!({})),
        ("POST", format!("/tasks/{party}/reopen"), json!({})),
        (
            "POST",
            "/tasks".into(),
            json!({ "content": "a", "parent_id": party }),
        ),
    ] {
        guest.err(method, &format!("{path}{end}"), body, 404).await;
    }
    for body in [
        json!({ "section_id": section }),
        json!({ "project_id": elsewhere }),
        json!({ "assignee_id": me }),
        json!({ "parent_id": milk }),
        json!({ "guest_name": "Eve" }),
        json!({ "position": 1 }),
    ] {
        let (status, _) = guest
            .call("PATCH", &format!("{path}/tasks/{milk}"), body.clone())
            .await;
        assert!(status.is_client_error(), "{body}");
    }
    guest
        .err(
            "POST",
            &format!("{path}/tasks"),
            json!({ "content": "a", "project_id": elsewhere }),
            422,
        )
        .await;
    assert_eq!(
        home.anna.find(&milk).await.unwrap()["assignee_id"],
        json!(me)
    );
    assert_eq!(home.anna.find(&party).await.unwrap()["completed_at"], NONE);
    // The rest of the API doesn't know about guests.
    guest.err("GET", "/state", NONE, 401).await;
}

#[tokio::test]
async fn an_account_of_the_visitor_plays_no_part() {
    let server = server().await;
    let mut home = setup(&server).await;
    home.add("Milk", NONE).await;
    let (_, path) = home.link(&["add"], NONE).await;
    // Even for the owner this is what others see.
    let view = home.anna.ok("GET", &path, NONE).await;
    assert_eq!(view["tasks"], json!([]));
    home.anna
        .ok("POST", &format!("{path}/tasks"), json!({ "content": "x" }))
        .await;
    let state = home.anna.state().await;
    let added = state["tasks"].as_array().unwrap().iter();
    let added = added.clone().find(|t| t["content"] == "x").unwrap();
    assert_eq!(added["created_by"], NONE);
    assert_eq!(added["guest_name"], "");
}

#[tokio::test]
async fn links_stop_working() {
    let server = server().await;
    let mut admin = server.register("root", None).await;
    let invite = admin.ok("POST", "/invites", NONE).await;
    let mut anna = server.register("anna", Some(&token(&invite))).await;
    let project = anna.project("Groceries").await;
    let user = anna.state().await["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut home = Setup { anna, project };
    let project = home.project.clone();
    let mut guest = server.client();
    let (id, path) = home.link(&["view", "add"], NONE).await;
    let link = format!("/links/{id}");
    guest.ok("GET", &path, NONE).await;

    // Turned off, and on again.
    home.anna
        .ok("PATCH", &link, json!({ "enabled": false }))
        .await;
    guest.err("GET", &path, NONE, 404).await;
    guest.err("GET", &format!("{path}/events"), NONE, 404).await;
    let add = format!("{path}/tasks");
    guest
        .err("POST", &add, json!({ "content": "a" }), 404)
        .await;
    home.anna
        .ok("PATCH", &link, json!({ "enabled": true }))
        .await;
    guest.ok("GET", &path, NONE).await;

    // Expired.
    let soon = chrono::Utc::now().timestamp_millis() + 400;
    home.anna
        .ok("PATCH", &link, json!({ "expires_at": soon }))
        .await;
    guest.ok("GET", &path, NONE).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    guest.err("GET", &path, NONE, 404).await;
    home.anna
        .ok("PATCH", &link, json!({ "expires_at": null }))
        .await;
    guest.ok("GET", &path, NONE).await;

    // The project was archived.
    let edit = format!("/projects/{project}");
    home.anna
        .ok("PATCH", &edit, json!({ "archived": true }))
        .await;
    guest.err("GET", &path, NONE, 404).await;
    home.anna
        .ok("PATCH", &edit, json!({ "archived": false }))
        .await;
    guest.ok("GET", &path, NONE).await;

    // The account was disabled.
    let account = format!("/admin/users/{user}");
    admin
        .ok("PATCH", &account, json!({ "disabled": true }))
        .await;
    guest.err("GET", &path, NONE, 404).await;
    admin
        .ok("PATCH", &account, json!({ "disabled": false }))
        .await;
    guest.ok("GET", &path, NONE).await;
    home.anna
        .ok(
            "POST",
            "/auth/login",
            json!({ "email": "anna@example.com", "password": "correct horse" }),
        )
        .await;

    // Deleted, by itself or with the project.
    let (_, other) = home.link(&["view"], NONE).await;
    home.anna.ok("DELETE", &link, NONE).await;
    guest.err("GET", &path, NONE, 404).await;
    guest.ok("GET", &other, NONE).await;
    home.anna.ok("DELETE", &edit, NONE).await;
    guest.err("GET", &other, NONE, 404).await;
    guest.err("GET", "/shared/nonsense", NONE, 404).await;
}

#[tokio::test]
async fn only_the_owner_manages_links() {
    let server = server().await;
    let mut home = setup(&server).await;
    let invite = home.anna.ok("POST", "/invites", NONE).await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    let (id, _) = home.link(&["view"], NONE).await;
    let links = format!("/projects/{}/links", home.project);
    let link = format!("/links/{id}");
    for expected in [404, 403] {
        bob.err("GET", &links, NONE, expected).await;
        bob.err("POST", &links, json!({ "view": true }), expected)
            .await;
        bob.err("PATCH", &link, json!({ "add": true }), expected)
            .await;
        bob.err("DELETE", &link, NONE, expected).await;
        // The second time as a member.
        if expected == 404 {
            let members = format!("/projects/{}/members", home.project);
            let who = json!({ "email": "bob@example.com" });
            home.anna.ok("POST", &members, who.clone()).await;
            home.anna.err("POST", &members, who, 400).await;
        }
    }
    let list = home.anna.ok("GET", &links, NONE).await;
    assert_eq!(list[0]["can"]["add"], false);
    assert_eq!(list[0]["last_used_at"], NONE);
    server
        .client()
        .ok("GET", &format!("/shared/{}", token(&list[0])), NONE)
        .await;
    let list = home.anna.ok("GET", &links, NONE).await;
    assert!(list[0]["last_used_at"].is_i64());
    // An inbox stays personal.
    let state = home.anna.state().await;
    let inbox = common::id(&state["projects"][0]);
    let path = format!("/projects/{inbox}/links");
    home.anna
        .err("POST", &path, json!({ "view": true }), 400)
        .await;
}

#[tokio::test]
async fn passwords_lock_a_link() {
    let server = server().await;
    let mut home = setup(&server).await;
    home.add("Milk", NONE).await;
    let (id, path) = home.link(&["view"], json!({ "password": "tulip" })).await;
    let (_, other) = home.link(&["view"], json!({ "password": "tulip" })).await;
    let mut guest = server.client();
    let enter = format!("{path}/password");
    guest.err("GET", &path, NONE, 401).await;
    guest.err("GET", &format!("{path}/events"), NONE, 401).await;
    guest
        .err("POST", &enter, json!({ "password": "rose" }), 403)
        .await;
    guest.err("GET", &path, NONE, 401).await;
    guest
        .ok("POST", &enter, json!({ "password": "tulip " }))
        .await;
    assert_eq!(names(&guest.ok("GET", &path, NONE).await), ["Milk"]);
    // Not for other links, also when they have the same password.
    guest.err("GET", &other, NONE, 401).await;

    // Until it changes.
    let link = format!("/links/{id}");
    let changed = home
        .anna
        .ok("PATCH", &link, json!({ "password": "daisy" }))
        .await;
    assert_eq!(changed["has_password"], true);
    assert!(!changed.to_string().contains("argon2"));
    guest.err("GET", &path, NONE, 401).await;

    // Guessing gets slow.
    for _ in 0..10 {
        guest
            .err("POST", &enter, json!({ "password": "guess" }), 403)
            .await;
    }
    guest
        .err("POST", &enter, json!({ "password": "daisy" }), 429)
        .await;
    // Other settings keep it, and it can be removed.
    let kept = home.anna.ok("PATCH", &link, json!({ "name": "New" })).await;
    assert_eq!(kept["has_password"], true);
    home.anna
        .ok("PATCH", &link, json!({ "password": null }))
        .await;
    guest.ok("GET", &path, NONE).await;
}

#[tokio::test]
async fn checking_off_can_be_undone() {
    let server = server().await;
    let mut home = setup(&server).await;
    let milk = home.add("Milk", NONE).await;
    let (_, path) = home.link(&["view", "complete"], NONE).await;
    let mut guest = server.client();
    let complete = format!("{path}/tasks/{milk}/complete");
    let reopen = format!("{path}/tasks/{milk}/reopen");
    guest.ok("POST", &complete, json!({})).await;
    let view = guest.ok("GET", &path, NONE).await;
    assert!(view["tasks"][0]["completed_at"].is_i64());
    guest.ok("POST", &reopen, json!({})).await;
    assert_eq!(home.anna.find(&milk).await.unwrap()["completed_at"], NONE);
    // It doesn't count for anyone.
    guest.ok("POST", &complete, json!({})).await;
    let stats = home.anna.ok("GET", "/export", NONE).await;
    assert!(stats["tasks"][0]["completed_at"].is_i64());

    // Recurring tasks go back to the date they had, with their subtasks.
    let plants = json!({ "due_date": "2027-01-05", "recurrence": "FREQ=WEEKLY" });
    let plants = home.add("Water plants", plants).await;
    let child = home
        .add("Fill the can", json!({ "parent_id": plants }))
        .await;
    let own = json!({ "today": "2027-01-05" });
    home.anna
        .ok("POST", &format!("/tasks/{child}/complete"), own)
        .await;
    let due = json!({ "due_date": "2027-01-05" });
    let complete = format!("{path}/tasks/{plants}/complete");
    let reopen = format!("{path}/tasks/{plants}/reopen");
    for _ in 0..2 {
        // Sent twice.
        guest.ok("POST", &complete, due.clone()).await;
    }
    // Someone who did the same arrives later. That's fine, and is not theirs to undo.
    let late = json!({ "today": "2027-01-05", "due_date": "2027-01-05" });
    let task_path = format!("/tasks/{plants}");
    home.anna
        .ok("POST", &format!("{task_path}/complete"), late)
        .await;
    let undo = format!("{task_path}/reopen?due_date=2027-01-05&own=true");
    home.anna.ok("POST", &undo, json!({})).await;
    let task = home.anna.find(&plants).await.unwrap();
    assert_eq!(task["due_date"], "2027-01-12");
    assert_eq!(home.anna.find(&child).await.unwrap()["completed_at"], NONE);
    for _ in 0..2 {
        guest.ok("POST", &reopen, due.clone()).await;
    }
    let task = home.anna.find(&plants).await.unwrap();
    assert_eq!(task["due_date"], "2027-01-05");
    assert!(home.anna.find(&child).await.unwrap()["completed_at"].is_i64());
    // What a guest did after someone else's stays done.
    let own = json!({ "today": "2027-01-05", "due_date": "2027-01-05" });
    home.anna
        .ok("POST", &format!("{task_path}/complete"), own)
        .await;
    let next = json!({ "due_date": "2027-01-12" });
    guest.ok("POST", &complete, next.clone()).await;
    home.anna.ok("POST", &undo, json!({})).await;
    let task = home.anna.find(&plants).await.unwrap();
    assert_eq!(task["due_date"], "2027-01-19");
    guest.ok("POST", &reopen, next).await;
    let back = json!({ "due_date": "2027-01-05" });
    home.anna.ok("PATCH", &task_path, back).await;
    // This isn't a way to pick a date.
    let odd = json!({ "due_date": "2020-01-01" });
    guest.ok("POST", &reopen, odd).await;
    let task = home.anna.find(&plants).await.unwrap();
    assert_eq!(task["due_date"], "2027-01-05");
}

#[tokio::test]
async fn input_has_limits() {
    let server = server().await;
    let mut home = setup(&server).await;
    let (_, path) = home.link(&["view", "add"], NONE).await;
    let mut guest = server.client();
    let add = format!("{path}/tasks");
    for body in [
        json!({}),
        json!({ "content": " " }),
        json!({ "content": "a".repeat(501) }),
        json!({ "content": "a", "description": "a".repeat(5001) }),
        json!({ "content": "a", "guest_name": "a".repeat(41) }),
        json!({ "content": "a", "labels": vec!["a"; 11] }),
        json!({ "content": "a", "priority": 9 }),
        json!({ "content": "a", "due_date": "tomorrow" }),
        json!({ "content": "a", "description": "a".repeat(100_000) }),
    ] {
        let (status, _) = guest.call("POST", &add, body).await;
        assert!(status.is_client_error());
    }
    // And there is an end to how much can be done.
    let mut refused = 0;
    for _ in 0..130 {
        let (status, _) = guest.call("POST", &add, json!({ "content": "a" })).await;
        assert!(status.is_success() || status == 429);
        refused += (status == 429) as usize;
    }
    assert!(refused >= 10, "{refused}");
    let state = home.anna.state().await;
    assert!(state["tasks"].as_array().unwrap().len() <= 120);
}

#[tokio::test(flavor = "multi_thread")]
async fn changes_are_sent_until_the_link_ends() {
    let server = server().await;
    let mut home = setup(&server).await;
    let (id, path) = home.link(&["view"], NONE).await;
    let request = Request::get(format!("/api{path}/events"))
        .body(Body::empty())
        .unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    let robots = response.headers().get("x-robots-tag").unwrap();
    assert_eq!(robots, "noindex, nofollow");
    let referrer = response.headers().get(header::REFERRER_POLICY).unwrap();
    assert_eq!(referrer, "no-referrer");
    let mut body = response.into_body();
    let mut next = async || {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame()).await;
        let data = frame.expect("something happens")?.unwrap();
        Some(String::from_utf8(data.into_data().unwrap().to_vec()).unwrap())
    };
    assert!(next().await.unwrap().contains("Groceries"));
    // Goes unnoticed, as it is somewhere else.
    home.anna.task(json!({ "content": "In my inbox" })).await;
    home.add("Milk", NONE).await;
    let update = next().await.unwrap();
    assert!(update.contains("Milk") && !update.contains("inbox"));
    let link = format!("/links/{id}");
    home.anna.ok("DELETE", &link, NONE).await;
    assert!(next().await.unwrap().contains("ended"));
    assert_eq!(next().await, None);
}

#[tokio::test]
async fn who_added_a_task_survives_the_trash() {
    let server = server().await;
    let mut home = setup(&server).await;
    let (_, path) = home.link(&["add"], NONE).await;
    let id = uuid::Uuid::new_v4().to_string();
    let new = json!({ "id": id, "content": "Eggs", "guest_name": " Sam " });
    let mut guest = server.client();
    guest
        .ok("POST", &format!("{path}/tasks"), new.clone())
        .await;
    let task = format!("/tasks/{id}");
    home.anna.ok("DELETE", &task, NONE).await;
    // Sending it again doesn't bring it back.
    guest.ok("POST", &format!("{path}/tasks"), new).await;
    assert!(home.anna.find(&id).await.is_none());
    home.anna.ok("POST", &format!("{task}/restore"), NONE).await;
    assert_eq!(home.anna.find(&id).await.unwrap()["guest_name"], "Sam");
}

/// Guests move repeating tasks on in the same way as people with an account.
#[tokio::test]
async fn guests_pass_on_turns_and_release_what_waits() {
    let server = server().await;
    let mut home = setup(&server).await;
    let project = home.project.clone();
    let invites = format!("/projects/{project}/invites");
    let invite = token(&home.anna.ok("POST", &invites, NONE).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    bob.call("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;
    let anna = common::id(&home.anna.state().await["user"]);
    let bob = common::id(&bob.state().await["user"]);
    let bins = json!({ "due_date": "2027-01-05", "recurrence": "FREQ=WEEKLY", "turns": [anna, bob], "wait_until": "2025-01-04" });
    let bins = home.add("Bins", bins).await;
    let after = home.add("Clean bins", json!({ "waits_for": bins })).await;
    home.add("Inside", json!({ "parent_id": after })).await;
    home.add("Someday", json!({ "wait_until": "2999-01-01" }))
        .await;
    let (_, path) = home.link(&["view", "complete"], NONE).await;
    let mut guest = server.client();
    let view = guest.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Bins"]);
    assert!(!view.to_string().contains(&bob), "{view}");

    let due = json!({ "due_date": "2027-01-05" });
    let complete = format!("{path}/tasks/{bins}/complete");
    guest.ok("POST", &complete, due.clone()).await;
    guest.ok("POST", &complete, due.clone()).await;
    let task = home.anna.find(&bins).await.unwrap();
    assert_eq!(task["assignee_id"], json!(bob));
    assert_eq!(task["due_date"], "2027-01-12");
    assert_eq!(task["wait_until"], "2025-01-11");
    assert!(task["last_done_at"].is_i64());
    let view = guest.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Bins", "Clean bins", "Inside"]);

    let reopen = format!("{path}/tasks/{bins}/reopen");
    guest.ok("POST", &reopen, due).await;
    let task = home.anna.find(&bins).await.unwrap();
    assert_eq!(task["assignee_id"], json!(anna));
    assert_eq!(task["due_date"], "2027-01-05");
    assert_eq!(task["wait_until"], "2025-01-04");
    assert_eq!(task["last_done_at"], NONE);
    let view = guest.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Bins"]);
}

#[tokio::test]
async fn guests_see_the_look_but_not_the_picture() {
    let server = server().await;
    let mut home = setup(&server).await;
    let (_, list) = home.link(&["view"], NONE).await;
    let (_, inbox) = home.link(&["add"], NONE).await;
    let look = json!({ "look": { "tint": "green", "header": "hills" } });
    let path = format!("/projects/{}/look", home.project);
    home.anna.ok("PUT", &path, look).await;
    let mut guest = server.client();
    let view = guest.ok("GET", &list, NONE).await;
    assert_eq!(view["look"]["tint"], "green");
    assert_eq!(view["look"]["header"], "hills");
    let view = guest.ok("GET", &inbox, NONE).await;
    assert_eq!(view["look"], NONE);
}

#[tokio::test]
async fn chores_done_by_guests_are_remembered() {
    let server = server().await;
    let mut home = setup(&server).await;
    let chore = json!({ "due_date": "2027-01-05", "recurrence": "FREQ=WEEKLY;FLEX=1" });
    let task = home.add("Water plants", chore).await;
    let (link, path) = home.link(&["view", "complete"], NONE).await;
    let done = json!({ "today": "2027-01-05", "due_date": "2027-01-05" });
    let mut guest = server.client();
    let (status, _) = guest
        .call("POST", &format!("{path}/tasks/{task}/complete"), done)
        .await;
    assert_eq!(status, 204);
    let last =
        async |anna: &mut Client<'_>| anna.find(&task).await.unwrap()["last_done_at"].clone();
    let before = last(&mut home.anna).await;
    assert!(before.is_i64());
    // From the trash.
    home.anna
        .ok("DELETE", &format!("/tasks/{task}"), NONE)
        .await;
    home.anna
        .ok("POST", &format!("/tasks/{task}/restore"), NONE)
        .await;
    assert_eq!(last(&mut home.anna).await, before);
    // Without the link.
    let links = format!("/links/{link}");
    home.anna.ok("DELETE", &links, NONE).await;
    assert_eq!(last(&mut home.anna).await, before);
}
