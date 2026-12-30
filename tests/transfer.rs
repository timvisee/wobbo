//! Moving everything from one server to another.

mod common;

use common::server;
use serde_json::{Value, json};

#[tokio::test]
async fn import_restores_what_an_export_has() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let me = anna.ok("GET", "/state", Value::Null).await["user"]["id"].clone();
    let id = uuid::Uuid::now_v7().to_string();
    let done = 1_767_225_600_000_i64;
    let project = json!({
        "id": id, "key": "wobbo:old", "inbox": false, "name": "Home", "color": "teal", "layout": "board",
        "archived": false, "favorite": true, "view": { "sort": "name" }, "sections": [],
        "tasks": [
            { "task": { "content": "Plants", "due_date": "2026-01-05", "recurrence": "FREQ=DAILY" }, "mine": true, "guest_name": "Gus",
              "done": [{ "at": done, "due_date": "2026-01-01" }, { "at": done + 5, "due_date": null }], "comments": [] },
            { "task": { "content": "By someone else" }, "completed_at": done, "done": [], "comments": [] },
        ],
    });
    let mut again = project.clone();
    again["id"] = json!(uuid::Uuid::now_v7().to_string());
    let preview = json!({ "projects": [again], "preview": true });
    let known = anna.ok("POST", "/import", preview.clone()).await;
    assert_eq!(known["known"], json!([]));
    anna.ok("POST", "/import", json!({ "projects": [project] }))
        .await;
    let known = anna.ok("POST", "/import", preview.clone()).await;
    assert!(known["known"][0]["at"].is_i64());

    let export = anna.ok("GET", "/export", Value::Null).await;
    let projects = export["projects"].as_array().unwrap();
    let home = projects
        .iter()
        .find(|project| project["id"] == *id)
        .unwrap();
    assert_eq!(home["favorite"], true);
    assert_eq!(home["view"]["sort"], "name");
    let tasks = export["tasks"].as_array().unwrap();
    let plants = tasks
        .iter()
        .find(|task| task["content"] == "Plants")
        .unwrap();
    assert_eq!(plants["assignee_id"], me);
    assert_eq!(plants["guest_name"], "Gus");
    assert_eq!(plants["last_done_at"], done + 5);
    let completions = export["completions"].as_array().unwrap();
    assert_eq!(completions.len(), 2);
    assert_eq!(completions[0]["due_date"], "2026-01-01");

    // Once it is gone there is nothing to warn about.
    anna.ok("DELETE", &format!("/projects/{id}"), Value::Null)
        .await;
    let known = anna.ok("POST", "/import", preview).await;
    assert_eq!(known["known"], json!([]));
}

/// What someone completed takes little space in a file, but others have to wait
/// while it is saved.
#[tokio::test]
async fn an_import_has_a_limit_for_everything() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut import = async |done: usize| {
        let project = json!({
            "id": uuid::Uuid::now_v7().to_string(), "inbox": false, "name": "Home", "color": "teal",
            "layout": "list", "archived": false, "sections": [],
            "tasks": [{ "task": { "content": "Plants" }, "done": vec![json!({ "at": 5 }); done], "comments": [] }],
        });
        let (status, _) = anna
            .call("POST", "/import", json!({ "projects": [project] }))
            .await;
        status.as_u16()
    };
    assert_eq!(import(3).await, 200);
    assert_eq!(import(100_001).await, 400);
}
