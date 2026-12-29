mod common;

use common::*;
use serde_json::{Value, json};

#[tokio::test]
async fn fills_an_empty_server() {
    let app = app_with(|_| {}).await;
    let people = app.demo("plenty of examples").await.unwrap();
    assert_eq!(people.len(), 3);

    let server = Server(app.clone().router());
    let mut robin = server.client();
    let login = json!({ "email": people[0], "password": "plenty of examples" });
    robin.ok("POST", "/auth/login", login).await;
    let state = robin.state().await;
    assert_eq!(state["user"]["is_admin"], true);
    let tasks = state["tasks"].as_array().unwrap();
    let some = |key: &str| tasks.iter().any(|task| !task[key].is_null());
    for key in [
        "due_date",
        "due_time",
        "recurrence",
        "parent_id",
        "waits_for",
        "wait_until",
        "assignee_id",
    ] {
        assert!(some(key), "no task has {key}");
    }
    assert_eq!(
        robin
            .ok("GET", "/trash", Value::Null)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Never mixes with what people have themselves.
    assert!(app.demo("plenty of examples").await.is_err());
    assert_eq!(robin.state().await["projects"], state["projects"]);
}
