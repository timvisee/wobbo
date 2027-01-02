//! Tasks that wait until a date or for another task, and how lists are shown.

mod common;

use axum::{body::Body, http::Request};
use common::{Client, Server, app_with, server, token};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const NONE: Value = Value::Null;

async fn waits(client: &mut Client<'_>, task: &str) -> Value {
    client.find(task).await.unwrap()["waits_for"].clone()
}

async fn wait(client: &mut Client<'_>, task: &str, other: &str) {
    let path = format!("/tasks/{task}");
    client
        .ok("PATCH", &path, json!({ "waits_for": other }))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn waits_for_a_date() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = json!({ "content": "Taxes", "wait_until": "2027-03-01" });
    let task = anna.task(task).await;
    assert_eq!(anna.find(&task).await.unwrap()["wait_until"], "2027-03-01");
    let path = format!("/tasks/{task}");
    // Other changes leave it alone.
    anna.ok("PATCH", &path, json!({ "priority": 1 })).await;
    assert_eq!(anna.find(&task).await.unwrap()["wait_until"], "2027-03-01");
    anna.err("PATCH", &path, json!({ "wait_until": "2027-3-1" }), 400)
        .await;
    anna.ok("PATCH", &path, json!({ "wait_until": null })).await;
    assert_eq!(anna.find(&task).await.unwrap()["wait_until"], NONE);
}

#[tokio::test(flavor = "multi_thread")]
async fn repeating_tasks_wait_again_the_next_time() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = json!({ "content": "Taxes", "due_date": "2027-04-30", "recurrence": "FREQ=YEARLY", "wait_until": "2027-04-01" });
    let task = anna.task(task).await;
    let path = format!("/tasks/{task}");
    let complete = json!({ "today": "2027-04-20", "due_date": "2027-04-30" });
    anna.ok("POST", &format!("{path}/complete"), complete.clone())
        .await;
    // Sent again, which changes nothing.
    anna.ok("POST", &format!("{path}/complete"), complete).await;
    let next = anna.find(&task).await.unwrap();
    assert_eq!(
        [&next["due_date"], &next["wait_until"]],
        ["2028-04-30", "2028-04-01"]
    );
    // An older client says nothing about waiting when undoing this.
    let undo = format!("{path}/reopen?due_date=2027-04-30");
    anna.ok("POST", &undo, NONE).await;
    let back = anna.find(&task).await.unwrap();
    assert_eq!(
        [&back["due_date"], &back["wait_until"]],
        ["2027-04-30", "2027-04-01"]
    );

    // Put off until after its date, which is just for this time.
    anna.ok("PATCH", &path, json!({ "wait_until": "2027-05-10" }))
        .await;
    let complete = json!({ "today": "2027-05-11", "due_date": "2027-04-30" });
    anna.ok("POST", &format!("{path}/complete"), complete).await;
    assert_eq!(anna.find(&task).await.unwrap()["wait_until"], NONE);
    anna.ok("POST", &undo, json!({ "wait_until": "2027-05-10" }))
        .await;
    assert_eq!(anna.find(&task).await.unwrap()["wait_until"], "2027-05-10");
}

#[tokio::test(flavor = "multi_thread")]
async fn waits_for_another_task() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let first = anna.task(json!({ "content": "Buy paint" })).await;
    let second = anna
        .task(json!({ "content": "Paint", "waits_for": first }))
        .await;
    let third = anna
        .task(json!({ "content": "Clean brushes", "waits_for": second }))
        .await;
    assert_eq!(waits(&mut anna, &second).await, first);

    // Not in circles, however long, and not for itself.
    let path = format!("/tasks/{first}");
    for other in [&first, &second, &third] {
        anna.err("PATCH", &path, json!({ "waits_for": other }), 400)
            .await;
    }
    // Nor for something it is part of, or that is part of it.
    let child = anna
        .task(json!({ "content": "White", "parent_id": first }))
        .await;
    let grandchild = anna
        .task(json!({ "content": "Matte", "parent_id": child }))
        .await;
    anna.err("PATCH", &path, json!({ "waits_for": grandchild }), 400)
        .await;
    let below = format!("/tasks/{grandchild}");
    anna.err("PATCH", &below, json!({ "waits_for": first }), 400)
        .await;
    // Other tasks can wait for a subtask.
    wait(&mut anna, &third, &grandchild).await;
    assert_eq!(waits(&mut anna, &third).await, grandchild);
}

#[tokio::test(flavor = "multi_thread")]
async fn completing_deleting_and_restoring() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let first = anna.task(json!({ "content": "Buy paint" })).await;
    let child = anna
        .task(json!({ "content": "White", "parent_id": first }))
        .await;
    let second = anna
        .task(json!({ "content": "Paint", "waits_for": child }))
        .await;
    let within = anna
        .task(json!({ "content": "Blue", "parent_id": first, "waits_for": child }))
        .await;
    let path = format!("/tasks/{first}");

    // The other task goes, along with what it waits for.
    anna.ok("DELETE", &path, NONE).await;
    assert_eq!(waits(&mut anna, &second).await, NONE);
    for _ in 0..2 {
        anna.ok("POST", &format!("{path}/restore"), NONE).await;
    }
    assert_eq!(waits(&mut anna, &second).await, child);
    assert_eq!(waits(&mut anna, &within).await, child);

    // Unless something else was chosen since.
    let other = anna.task(json!({ "content": "Other" })).await;
    anna.ok("DELETE", &path, NONE).await;
    wait(&mut anna, &second, &other).await;
    anna.ok("POST", &format!("{path}/restore"), NONE).await;
    assert_eq!(waits(&mut anna, &second).await, other);

    // A task that waits comes back waiting, unless that would be a circle.
    anna.ok("DELETE", &format!("/tasks/{second}"), NONE).await;
    anna.ok("POST", &format!("/tasks/{second}/restore"), NONE)
        .await;
    assert_eq!(waits(&mut anna, &second).await, other);
    anna.ok("DELETE", &format!("/tasks/{second}"), NONE).await;
    anna.ok("DELETE", &format!("/tasks/{other}"), NONE).await;
    anna.ok("POST", &format!("/tasks/{second}/restore"), NONE)
        .await;
    assert_eq!(waits(&mut anna, &second).await, NONE);

    // Something that was deleted while offline is no reason to refuse.
    let late = anna
        .task(json!({ "content": "Late", "waits_for": other }))
        .await;
    assert_eq!(waits(&mut anna, &late).await, NONE);
}

#[tokio::test(flavor = "multi_thread")]
async fn completing_a_repeating_task_lets_go() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let shop =
        json!({ "content": "Groceries", "due_date": "2027-01-05", "recurrence": "FREQ=WEEKLY" });
    let shop = anna.task(shop).await;
    let list = anna
        .task(json!({ "content": "List", "parent_id": shop }))
        .await;
    let pay = anna
        .task(json!({ "content": "Pay", "parent_id": shop, "waits_for": list }))
        .await;
    let cook = anna
        .task(json!({ "content": "Cook", "waits_for": shop }))
        .await;
    let share = anna
        .task(json!({ "content": "Share the list", "waits_for": list }))
        .await;

    let complete = json!({ "today": "2027-01-05", "due_date": "2027-01-05" });
    anna.ok("POST", &format!("/tasks/{shop}/complete"), complete)
        .await;
    assert_eq!(waits(&mut anna, &cook).await, NONE);
    assert_eq!(waits(&mut anna, &share).await, NONE);
    // Between subtasks it is the same every time.
    assert_eq!(waits(&mut anna, &pay).await, list);

    let undo = format!("/tasks/{shop}/reopen?due_date=2027-01-05");
    let released = json!({ "released": [[cook, shop], [share, list]] });
    for _ in 0..2 {
        anna.ok("POST", &undo, released.clone()).await;
    }
    assert_eq!(waits(&mut anna, &cook).await, shop);
    assert_eq!(waits(&mut anna, &share).await, list);
}

#[tokio::test(flavor = "multi_thread")]
async fn for_tasks_that_someone_can_see() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let secret = anna.task(json!({ "content": "Secret" })).await;
    let first = anna
        .task(json!({ "content": "First", "project_id": project }))
        .await;
    let second = json!({ "content": "Second", "project_id": project, "waits_for": first });
    let second = anna.task(second).await;
    let path = format!("/tasks/{second}");
    // Someone without access can't tell whether a task exists.
    let link = anna.ok("POST", "/invites", NONE).await;
    let mut ben = server.register("ben", Some(&token(&link))).await;
    let members = format!("/projects/{project}/members");
    anna.ok("POST", &members, json!({ "email": "ben@example.com" }))
        .await;
    for other in [secret.as_str(), &uuid::Uuid::new_v4().to_string()] {
        ben.ok("PATCH", &path, json!({ "waits_for": other })).await;
        assert_eq!(waits(&mut ben, &second).await, NONE);
    }

    // Moving one of them to another project keeps it.
    wait(&mut anna, &second, &first).await;
    let inbox = anna.find(&secret).await.unwrap()["project_id"].clone();
    anna.ok(
        "PATCH",
        &format!("/tasks/{first}"),
        json!({ "project_id": inbox }),
    )
    .await;
    assert_eq!(waits(&mut anna, &second).await, first);
    // Ben can't see it anymore, but hears that there is something to wait for.
    assert_eq!(waits(&mut ben, &second).await, first);
    assert_eq!(ben.state().await["waits_elsewhere"], json!([first]));
    assert_eq!(anna.state().await["waits_elsewhere"], json!([]));
    ben.ok("PATCH", &path, json!({ "priority": 1, "waits_for": first }))
        .await;
    assert_eq!(waits(&mut ben, &second).await, first);
    // Also when undoing that it no longer waits.
    ben.ok("PATCH", &path, json!({ "waits_for": null })).await;
    assert_eq!(waits(&mut ben, &second).await, NONE);
    wait(&mut ben, &second, &first).await;
    assert_eq!(waits(&mut ben, &second).await, first);
    wait(&mut anna, &second, &secret).await;
    let activity = ben.ok("GET", &format!("{path}/activity"), NONE).await;
    assert!(!activity.to_string().contains("Secret"), "{activity}");

    let ben_id = common::id(&ben.state().await["user"]);
    let mut changes = app.hub_changes();
    let complete = format!("/tasks/{secret}/complete");
    anna.ok("POST", &complete, json!({ "today": "2027-01-01" }))
        .await;
    let mut heard = false;
    while let Ok(change) = changes.try_recv() {
        heard |= change.includes(&ben_id);
    }
    assert!(heard);
    assert_eq!(ben.state().await["waits_elsewhere"], json!([]));
    let parent = anna.task(json!({ "content": "Parent" })).await;
    let a = anna
        .task(json!({ "content": "A", "parent_id": parent }))
        .await;
    let b = anna
        .task(json!({ "content": "B", "parent_id": parent, "waits_for": a }))
        .await;
    anna.ok(
        "PATCH",
        &format!("/tasks/{parent}"),
        json!({ "project_id": project }),
    )
    .await;
    assert_eq!(waits(&mut anna, &b).await, a);
    // Becoming a subtask of what it waits for.
    anna.ok("PATCH", &format!("/tasks/{b}"), json!({ "parent_id": a }))
        .await;
    assert_eq!(waits(&mut anna, &b).await, NONE);
}

#[tokio::test(flavor = "multi_thread")]
async fn views_are_personal() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}");
    let of = |state: &Value| {
        let projects = state["projects"].as_array().unwrap();
        let found = projects.iter().find(|p| p["id"] == *project).unwrap();
        found["view"].clone()
    };
    assert_eq!(of(&anna.state().await), json!({}));
    let view = json!({ "sort": "date", "waiting": true });
    anna.ok("PATCH", &path, json!({ "view": view })).await;
    assert_eq!(of(&anna.state().await), view);
    let link = anna.ok("POST", "/invites", NONE).await;
    let mut ben = server.register("ben", Some(&token(&link))).await;
    let members = format!("{path}/members");
    anna.ok("POST", &members, json!({ "email": "ben@example.com" }))
        .await;
    assert_eq!(of(&ben.state().await), json!({}));
    ben.ok("PATCH", &path, json!({ "view": { "sort": "name" } }))
        .await;
    assert_eq!(of(&anna.state().await), view);
    let long = json!({ "view": { "sort": "x".repeat(2000) } });
    anna.err("PATCH", &path, long, 400).await;
    anna.err("PATCH", &path, json!({ "view": "date" }), 422)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn import_keeps_what_waits() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = |content: &str, waits_for: Value| json!({ "task": { "content": content, "wait_until": "2027-03-01" }, "waits_for": waits_for, "comments": [] });
    let tasks = [
        task("A", json!(1)),
        task("B", NONE),
        task("C", json!(9)),
        task("D", json!(3)),
    ];
    let project = json!({ "id": uuid::Uuid::new_v4().to_string(), "inbox": false, "name": "Home", "color": "teal", "layout": "list", "archived": false, "sections": [], "tasks": tasks });
    anna.ok("POST", "/import", json!({ "projects": [project] }))
        .await;
    let state = anna.state().await;
    let find = |name: &str| {
        let tasks = state["tasks"].as_array().unwrap();
        tasks.iter().find(|task| task["content"] == name).unwrap()
    };
    assert_eq!(find("A")["waits_for"], find("B")["id"]);
    assert_eq!(find("A")["wait_until"], "2027-03-01");
    // Nonsense is left out.
    assert_eq!(find("C")["waits_for"], NONE);
    assert_eq!(find("D")["waits_for"], NONE);
}

/// Checking each task looks at all that it waits for.
#[tokio::test]
async fn long_chains_do_not_keep_the_server_busy() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let count = 1000;
    let tasks: Vec<_> = (0..count)
        .map(|n: usize| {
            let before = n.checked_sub(1);
            json!({ "task": { "content": n.to_string() }, "waits_for": before, "comments": [] })
        })
        .collect();
    let project = json!({
        "id": uuid::Uuid::now_v7().to_string(), "inbox": false, "name": "Steps", "color": "teal",
        "layout": "list", "archived": false, "sections": [], "tasks": tasks,
    });
    anna.ok("POST", "/import", json!({ "projects": [project] }))
        .await;
    let state = anna.state().await;
    let tasks = state["tasks"].as_array().unwrap();
    assert_eq!(tasks.len(), count);
    let waiting = |n: usize| {
        let name = n.to_string();
        let task = tasks
            .iter()
            .find(|task| task["content"].as_str() == Some(&name));
        !task.unwrap()["waits_for"].is_null()
    };
    assert!((1..=100).all(waiting));
    // Those that go too far just don't wait.
    assert!(!waiting(101));
    assert!(waiting(102));
}

#[tokio::test]
async fn waits_again_when_both_come_back() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let first = anna.task(json!({ "content": "Buy paint" })).await;
    let task = json!({ "content": "Paint", "waits_for": first });
    let second = anna.task(task).await;
    let both = [&first, &second];
    for order in [[0, 1], [1, 0]] {
        for back in [[0, 1], [1, 0]] {
            for i in order {
                anna.ok("DELETE", &format!("/tasks/{}", both[i]), NONE)
                    .await;
            }
            for i in back {
                anna.ok("POST", &format!("/tasks/{}/restore", both[i]), NONE)
                    .await;
            }
            let task = anna.find(&second).await.unwrap();
            assert_eq!(task["waits_for"], *first, "{order:?} {back:?}");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn archived_sections_are_left_out() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Garden").await;
    let section = anna
        .ok(
            "POST",
            &format!("/projects/{project}/sections"),
            json!({ "name": "Summer" }),
        )
        .await;
    let section = section["id"].as_str().unwrap().to_owned();
    let task = json!({ "content": "Mow", "project_id": project, "section_id": section, "due_date": "2035-03-01" });
    let task = anna.task(task).await;
    let sub = anna
        .task(json!({ "content": "Front", "parent_id": task }))
        .await;
    let done = json!({ "content": "Dig", "project_id": project, "section_id": section });
    let done = anna.task(done).await;
    let complete = format!("/tasks/{done}/complete");
    anna.ok("POST", &complete, json!({ "today": "2027-01-01" }))
        .await;
    let calendar = anna.ok("POST", "/me/calendar", NONE).await;
    let calendar = calendar["path"].as_str().unwrap().to_owned();
    let feed = async || {
        let request = Request::get(&calendar).body(Body::empty()).unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        String::from_utf8(body.to_vec()).unwrap()
    };
    let link = json!({ "name": "Neighbors", "view": true, "done": true });
    let links = format!("/projects/{project}/links");
    let guests = format!("/shared/{}", token(&anna.ok("POST", &links, link).await));
    assert!(feed().await.contains("Mow"));
    let seen = anna.ok("GET", &guests, NONE).await;
    assert_eq!(seen["tasks"].as_array().unwrap().len(), 2);

    let path = format!("/sections/{section}");
    anna.ok("PATCH", &path, json!({ "archived": true })).await;
    assert!(!feed().await.contains("Mow"));
    let seen = anna.ok("GET", &guests, NONE).await;
    assert_eq!(seen["tasks"], json!([]));
    assert_eq!(seen["sections"], json!([]));
    let state = anna.state().await;
    assert_eq!(state["sections"][0]["archived"], true);
    assert_eq!(state["sections"][0]["name"], "Summer");
    assert!(anna.find(&sub).await.is_some());
    // It's still there for the app, to show what is in it.
    assert!(anna.find(&task).await.is_some());
    anna.ok("PATCH", &path, json!({ "name": "Winter" })).await;
    let state = anna.state().await;
    assert_eq!(state["sections"][0]["archived"], true);
    assert_eq!(state["sections"][0]["name"], "Winter");
    anna.ok("PATCH", &path, json!({ "archived": false })).await;
    assert_eq!(anna.state().await["sections"][0]["archived"], false);
}

#[tokio::test(flavor = "multi_thread")]
async fn names_with_links_to_other_tasks() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", Value::Null).await);
    let mut ben = server.register("ben", Some(&invite)).await;
    let paint = anna.task(json!({ "content": "Buy paint" })).await;
    let secret = ben.task(json!({ "content": "Secret" })).await;
    let link = |id: &str| format!("http://localhost/today?task={id}");
    let name = format!("**Ask** about [Buy paint]({}) today", link(&paint));
    let ask = json!({ "content": name, "description": link(&secret), "due_date": "2027-04-30" });
    let ask = anna.task(ask).await;
    assert_eq!(anna.find(&ask).await.unwrap()["content"], name);
    assert_eq!(anna.state().await["mentioned"], json!([]));

    // Clients don't know about completed tasks otherwise. Not about those of others.
    for (who, id) in [(&mut anna, &paint), (&mut ben, &secret)] {
        let path = format!("/tasks/{id}/complete");
        who.ok("POST", &path, json!({ "today": "2027-01-01" }))
            .await;
    }
    let expected = json!([{ "id": paint, "content": "Buy paint" }]);
    assert_eq!(anna.state().await["mentioned"], expected);

    let calendar = anna.ok("POST", "/me/calendar", NONE).await;
    let request = Request::get(calendar["path"].as_str().unwrap());
    let request = request.body(Body::empty()).unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(text.contains("SUMMARY:Ask about Buy paint today"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn undoing_reaches_projects_of_others() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let link = anna.ok("POST", "/invites", NONE).await;
    let mut ben = server.register("ben", Some(&token(&link))).await;
    let project = anna.project("Home").await;
    let members = format!("/projects/{project}/members");
    anna.ok("POST", &members, json!({ "email": "ben@example.com" }))
        .await;
    let bins = json!({ "content": "Bins", "project_id": project, "due_date": "2027-01-01", "recurrence": "FREQ=WEEKLY" });
    let bins = anna.task(bins).await;
    let own = ben
        .task(json!({ "content": "Clean them", "waits_for": bins }))
        .await;
    let path = format!("/tasks/{bins}");
    let complete = json!({ "today": "2027-01-01", "due_date": "2027-01-01" });
    // Without knowing about the other task, and like the API without any details.
    for details in [json!({ "released": [] }), NONE] {
        anna.ok("POST", &format!("{path}/complete"), complete.clone())
            .await;
        assert_eq!(waits(&mut ben, &own).await, NONE);
        let undo = format!("{path}/reopen?due_date=2027-01-01");
        anna.ok("POST", &undo, details).await;
        assert_eq!(anna.find(&bins).await.unwrap()["due_date"], "2027-01-01");
        assert_eq!(waits(&mut ben, &own).await, bins);
    }
}
