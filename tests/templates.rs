//! Saving templates, and adding everything in one at once.

mod common;

use common::{Client, server, token};
use serde_json::{Value, json};

fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn data(tasks: Value) -> Value {
    json!({ "version": 1, "kind": "project", "color": "blue", "layout": "list", "sections": [], "tasks": tasks, "later": true })
}

async fn templates(client: &mut Client<'_>) -> Vec<Value> {
    client.state().await["templates"]
        .as_array()
        .unwrap()
        .clone()
}

#[tokio::test]
async fn templates_are_personal() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", json!({})).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let path = format!("/templates/{}", new_id());
    let content = "Weird \\u0000 \u{0} text";
    let body = json!({ "name": " Trip ", "data": data(json!([{ "content": content }])) });
    anna.ok("PUT", &path, body.clone()).await;
    anna.ok("PUT", &path, body.clone()).await;
    let saved = templates(&mut anna).await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0]["name"], "Trip");
    // Exactly as it was, including what the server doesn't know.
    assert_eq!(saved[0]["data"], body["data"]);

    assert!(templates(&mut bob).await.is_empty());
    let other = json!({ "name": "Mine now", "data": data(json!([])) });
    bob.err("PUT", &path, other.clone(), 404).await;
    bob.ok("DELETE", &path, Value::Null).await;
    assert_eq!(templates(&mut anna).await[0]["name"], "Trip");
    let export = anna.ok("GET", "/export", Value::Null).await;
    assert_eq!(export["templates"][0]["name"], "Trip");

    anna.ok("PUT", &path, other).await;
    assert_eq!(templates(&mut anna).await[0]["name"], "Mine now");
    anna.ok("DELETE", &path, Value::Null).await;
    anna.ok("DELETE", &path, Value::Null).await;
    assert!(templates(&mut anna).await.is_empty());

    let mut nobody = server.client();
    nobody.err("PUT", &path, json!({}), 401).await;
}

#[tokio::test]
async fn templates_have_limits() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let path = || format!("/templates/{}", new_id());
    let save = |data: Value| json!({ "name": "A", "data": data });
    for bad in [json!(1), json!({ "version": 1 }), json!({ "tasks": [] })] {
        anna.err("PUT", &path(), save(bad), 400).await;
    }
    anna.err("PUT", "/templates/nope", save(data(json!([]))), 400)
        .await;
    let many = vec![json!({ "content": "a" }); 2001];
    anna.err("PUT", &path(), save(data(json!(many))), 400).await;
    let large = |size| save(data(json!([{ "content": "a".repeat(size) }])));
    anna.err("PUT", &path(), large(500_000), 400).await;
    let first = path();
    anna.ok("PUT", &first, large(490_000)).await;
    for _ in 0..3 {
        anna.ok("PUT", &path(), large(490_000)).await;
    }
    anna.err("PUT", &path(), large(490_000), 400).await;
    // Replacing one takes no more room.
    anna.ok("PUT", &first, large(490_000)).await;
}

#[tokio::test]
async fn using_a_template_adds_everything_once() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let [project, section, top, child] = [(); 4].map(|_| new_id());
    let body = json!({
        "project": { "id": project, "name": "Trip", "color": "blue", "layout": "board" },
        "sections": [{ "id": section, "name": "Clothes" }],
        "tasks": [
            { "id": top, "content": "Pack", "section_id": section, "due_date": "2027-01-05", "recurrence": "FREQ=DAILY", "labels": ["a"] },
            { "id": child, "content": "Socks", "parent_id": top },
        ],
    });
    anna.ok("POST", "/templates/use", body.clone()).await;
    anna.ok("POST", "/templates/use", body.clone()).await;
    let state = anna.state().await;
    let projects = state["projects"].as_array().unwrap();
    let added = projects.iter().find(|p| p["id"] == *project).unwrap();
    assert_eq!(projects.len(), 2);
    assert_eq!(added["layout"], "board");
    assert_eq!(state["tasks"].as_array().unwrap().len(), 2);
    let child = anna.find(&child).await.unwrap();
    assert_eq!(child["project_id"], *project);
    assert_eq!(child["section_id"], *section);
    assert_eq!(child["parent_id"], *top);
    assert_eq!(anna.find(&top).await.unwrap()["labels"], json!(["a"]));

    // To a project that exists. Sent again after deleting what it added.
    let task = new_id();
    let body = json!({ "project_id": project, "sections": [], "tasks": [{ "id": task, "content": "More" }] });
    anna.ok("POST", "/templates/use", body.clone()).await;
    anna.ok("DELETE", &format!("/tasks/{task}"), Value::Null)
        .await;
    anna.ok("POST", "/templates/use", body).await;
    assert!(anna.find(&task).await.is_none());
}

#[tokio::test]
async fn using_a_template_is_all_or_nothing() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", json!({})).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let bob_id = bob.state().await["user"]["id"].clone();
    let secret = anna.project("Secret").await;
    let secret_task = anna
        .task(json!({ "content": "Hidden", "project_id": secret }))
        .await;
    let own = bob.project("Own").await;
    let good = json!({ "id": new_id(), "content": "Good" });
    for bad in [
        json!({ "content": "No ID" }),
        json!({ "id": new_id(), "content": " " }),
        json!({ "id": new_id(), "content": "Bad", "due_date": "soon" }),
        json!({ "id": new_id(), "content": "Bad", "parent_id": secret_task }),
    ] {
        let body = json!({ "project_id": own, "sections": [{ "id": new_id(), "name": "New" }], "tasks": [good, bad] });
        let (status, _) = bob.call("POST", "/templates/use", body).await;
        assert!(status.is_client_error());
    }
    // Nor to or from projects of others.
    let body = json!({ "project_id": secret, "sections": [], "tasks": [good] });
    bob.err("POST", "/templates/use", body, 404).await;
    let source = format!("/templates/source/{secret}");
    bob.err("GET", &source, Value::Null, 404).await;
    let state = bob.state().await;
    assert_eq!(state["tasks"], json!([]));
    assert_eq!(state["sections"], json!([]));
    assert_eq!(anna.state().await["tasks"].as_array().unwrap().len(), 1);

    // People who have no access by now are left out, and so are sections that are gone.
    let id = new_id();
    let body = json!({ "project_id": secret, "sections": [], "tasks": [{ "id": id, "content": "A", "assignee_id": bob_id, "section_id": new_id(), "turns": [bob_id, new_id()] }] });
    anna.ok("POST", "/templates/use", body).await;
    assert_eq!(anna.find(&id).await.unwrap()["assignee_id"], Value::Null);

    // The source has completed tasks and their labels too.
    let done = anna
        .task(json!({ "content": "Done", "project_id": secret, "labels": ["x"] }))
        .await;
    let today = json!({ "today": "2027-01-05" });
    anna.ok("POST", &format!("/tasks/{done}/complete"), today)
        .await;
    let all = anna.ok("GET", &source, Value::Null).await;
    let all = all.as_array().unwrap();
    assert_eq!(all.len(), 3);
    assert!(
        all.iter()
            .any(|t| t["id"] == *done && t["labels"] == json!(["x"]))
    );
}

#[tokio::test]
async fn a_project_to_change_a_template() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", json!({})).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let (id, task) = (new_id(), new_id());
    let editing = json!({ "template": new_id(), "day": "2026-07-01", "given": { (task.clone()): { "day": 2, "due_date": "2026-07-03" } } });
    anna.ok(
        "POST",
        "/templates/use",
        json!({
            "project": { "id": id, "name": "Trip (template)", "color": "blue", "layout": "list", "editing": editing },
            "sections": [],
            "tasks": [{ "id": task, "content": "Pack", "due_date": "2026-07-03" }],
        }),
    )
    .await;
    let path = format!("/projects/{id}");
    anna.ok(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "bob@example.com" }),
    )
    .await;
    let find = |state: &Value| -> Value {
        let projects = state["projects"].as_array().unwrap();
        projects
            .iter()
            .find(|project| project["id"] == id.as_str())
            .unwrap()
            .clone()
    };
    // On all devices of its owner, but others don't have the template.
    assert_eq!(find(&anna.state().await)["editing"], editing);
    assert!(find(&bob.state().await).get("editing").is_none());
    bob.err("PATCH", &path, json!({ "editing": null }), 403)
        .await;

    anna.ok("PATCH", &path, json!({ "name": "Trip" })).await;
    assert_eq!(find(&anna.state().await)["editing"], editing);
    anna.ok("PATCH", &path, json!({ "editing": null })).await;
    assert!(find(&anna.state().await).get("editing").is_none());

    // It's an ordinary project for who gets it after her.
    anna.ok("PATCH", &path, json!({ "editing": editing })).await;
    let bob_id = common::id(&bob.state().await["user"]);
    let admin = json!({ "is_admin": true });
    anna.ok("PATCH", &format!("/admin/users/{bob_id}"), admin)
        .await;
    anna.ok("POST", "/me/delete", json!({ "password": "correct horse" }))
        .await;
    assert!(find(&bob.state().await).get("editing").is_none());
}
