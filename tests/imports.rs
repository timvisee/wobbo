//! Importing the same again, which only adds what is new.

mod common;

use common::{Client, server};
use serde_json::{Value, json};

fn task(name: &str, more: Value) -> Value {
    let mut task = json!({ "task": { "content": name }, "comments": [] });
    for (key, value) in more.as_object().into_iter().flatten() {
        task[key] = value.clone();
    }
    task
}

fn project(key: &str, name: &str, tasks: &[Value]) -> Value {
    json!({ "id": uuid::Uuid::new_v4().to_string(), "key": key, "inbox": name == "Inbox", "name": name,
        "color": "teal", "layout": "list", "archived": false, "sections": ["A", "B"], "tasks": tasks })
}

/// Import and return how many were added and completed. A preview has to agree.
async fn import(client: &mut Client<'_>, project: Value) -> (i64, i64) {
    let before = client.state().await;
    let body = json!({ "projects": [project], "preview": true });
    let preview = client.ok("POST", "/import", body.clone()).await;
    assert_eq!(client.state().await["tasks"], before["tasks"]);
    let result = client
        .ok("POST", "/import", json!({ "projects": body["projects"] }))
        .await;
    assert_eq!(result["known"], preview["known"]);
    (
        result["tasks"].as_i64().unwrap(),
        result["completed"].as_i64().unwrap(),
    )
}

/// Names of open tasks in the order of the list, apart from the inbox.
async fn open(client: &mut Client<'_>) -> Vec<String> {
    let state = client.state().await;
    let mut tasks = state["tasks"].as_array().unwrap().clone();
    tasks.retain(|task| task["completed_at"].is_null());
    tasks.sort_by_key(|task| task["position"].as_i64());
    tasks
        .iter()
        .map(|task| task["content"].as_str().unwrap().to_owned())
        .collect()
}

async fn id_of(client: &mut Client<'_>, name: &str) -> String {
    let state = client.state().await;
    let mut tasks = state["tasks"].as_array().unwrap().iter();
    let task = tasks.find(|task| task["content"] == name).unwrap();
    task["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn importing_again_only_adds_what_is_new() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let first = [
        task("Milk", json!({ "section": 0 })),
        task("Milk", json!({ "section": 1 })),
        task("Trip", json!({})),
        task("Pack", json!({ "parent": 2 })),
        task("Bin", json!({})),
        task("Rename me", json!({})),
        task("Later", json!({})),
        task("Again", json!({ "completed_at": 1_767_225_600_000_i64 })),
    ];
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &first)).await,
        (8, 0)
    );
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &first)).await,
        (0, 0)
    );

    // What someone did here stays.
    let bin = id_of(&mut anna, "Bin").await;
    anna.ok("DELETE", &format!("/tasks/{bin}"), Value::Null)
        .await;
    let renamed = id_of(&mut anna, "Rename me").await;
    let body = json!({ "content": "Renamed" });
    anna.ok("PATCH", &format!("/tasks/{renamed}"), body).await;
    let again: Vec<_> = first
        .iter()
        .cloned()
        .chain([
            task("New", json!({ "section": 0 })),
            task("Passport", json!({ "parent": 3 })),
        ])
        .collect();
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &again)).await,
        (2, 0)
    );
    let expected = [
        "Milk", "Milk", "Trip", "Pack", "Renamed", "Later", "New", "Passport",
    ];
    assert_eq!(open(&mut anna).await, expected);
    let state = anna.state().await;
    assert_eq!(state["projects"].as_array().unwrap().len(), 2);
    assert_eq!(state["sections"].as_array().unwrap().len(), 2);
    let pack = id_of(&mut anna, "Pack").await;
    let passport = id_of(&mut anna, "Passport").await;
    assert_eq!(
        anna.find(&passport).await.unwrap()["parent_id"],
        json!(pack)
    );

    // Completed there since, but once.
    let mut done = again.clone();
    done[6]["completed_at"] = json!(1_767_225_600_000_i64);
    let total = anna.ok("GET", "/stats", Value::Null).await["total"]
        .as_i64()
        .unwrap();
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &done)).await,
        (0, 1)
    );
    assert!(!open(&mut anna).await.contains(&"Later".to_owned()));
    assert_eq!(
        anna.ok("GET", "/stats", Value::Null).await["total"],
        total + 1
    );
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &done)).await,
        (0, 0)
    );

    // Another project with the same name, and one that was deleted.
    let other = [task("Something else", json!({}))];
    assert_eq!(
        import(&mut anna, project("csv:2", "Home", &other)).await,
        (1, 0)
    );
    assert_eq!(anna.state().await["projects"].as_array().unwrap().len(), 3);
    let trip = id_of(&mut anna, "Trip").await;
    let trip = anna.find(&trip).await.unwrap();
    let path = format!("/projects/{}", trip["project_id"].as_str().unwrap());
    anna.ok("DELETE", &path, Value::Null).await;
    assert_eq!(
        import(&mut anna, project("csv:1", "Home", &first)).await,
        (8, 0)
    );
}

#[tokio::test]
async fn recognizes_what_came_from_elsewhere() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    // From before this was kept, also in the inbox.
    let home = anna.project("Home").await;
    for name in ["Milk", "Bread", "Eggs"] {
        anna.task(json!({ "content": name, "project_id": home }))
            .await;
        anna.task(json!({ "content": name })).await;
    }
    let done = 1_767_225_600_000_i64;
    let tasks = [
        task("Milk", json!({ "source": "1" })),
        task("Bread", json!({ "source": "2", "completed_at": done })),
        task(
            "Tea",
            json!({ "source": "3", "completed_at": done, "done": [] }),
        ),
        // The same as the first, but not the same one.
        task("Milk", json!({ "source": "4" })),
    ];
    for (key, name) in [("csv:a", "home"), ("csv:b", "Inbox")] {
        assert_eq!(
            import(&mut anna, project(key, name, &tasks)).await,
            (2, 1),
            "{name}"
        );
        assert_eq!(
            import(&mut anna, project(key, name, &tasks)).await,
            (0, 0),
            "{name}"
        );
    }
    assert_eq!(anna.state().await["projects"].as_array().unwrap().len(), 2);
    assert_eq!(open(&mut anna).await.len(), 6);

    // Something that is still to do keeps what it is part of open.
    let trip = [
        task("Trip", json!({ "source": "t" })),
        task("Pack", json!({ "source": "p", "parent": 0 })),
    ];
    assert_eq!(
        import(&mut anna, project("csv:t", "Trip", &trip)).await,
        (2, 0)
    );
    let parent = id_of(&mut anna, "Trip").await;
    anna.task(json!({ "content": "Only here", "parent_id": parent }))
        .await;
    let trip = trip.map(|mut task| {
        task["completed_at"] = json!(done);
        task
    });
    assert_eq!(
        import(&mut anna, project("csv:t", "Trip", &trip)).await,
        (0, 1)
    );
    assert!(anna.find(&parent).await.unwrap()["completed_at"].is_null());

    // Our own export has the IDs from here.
    let mine = [
        task("Another name", json!({ "source": parent })),
        task(
            "Missing",
            json!({ "source": uuid::Uuid::new_v4().to_string() }),
        ),
    ];
    let id = anna.find(&parent).await.unwrap()["project_id"].clone();
    let key = format!("wobbo:{}", id.as_str().unwrap());
    assert_eq!(
        import(&mut anna, project(&key, "Trip", &mine)).await,
        (1, 0)
    );
}

#[tokio::test]
async fn what_was_checked_off_here_stays_that_way() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let daily = json!({ "content": "Water", "due_date": "2027-01-05", "recurrence": "FREQ=DAILY" });
    // With the IDs of an account, and by name as in a backup.
    for (key, ids) in [("csv:a", true), ("csv:b", false)] {
        let mut tasks = vec![task("Milk", json!({})), task("Bread", json!({}))];
        tasks.push(json!({ "task": daily, "comments": [] }));
        if ids {
            for (index, task) in tasks.iter_mut().enumerate() {
                task["source"] = json!(format!("{key}{index}"));
            }
        }
        assert_eq!(import(&mut anna, project(key, key, &tasks)).await, (3, 0));
        let state = anna.state().await;
        let project_id = state["projects"].as_array().unwrap().iter();
        let project_id = project_id.clone().find(|p| p["name"] == key).unwrap()["id"].clone();
        for item in state["tasks"].as_array().unwrap() {
            if item["project_id"] == project_id && item["content"] != "Bread" {
                let path = format!("/tasks/{}/complete", item["id"].as_str().unwrap());
                let done = json!({ "today": "2027-01-05", "due_date": item["due_date"] });
                anna.ok("POST", &path, done).await;
            }
        }
        // They are still open in the other app.
        for _ in 0..2 {
            assert_eq!(import(&mut anna, project(key, key, &tasks)).await, (0, 0));
        }
        let state = anna.state().await;
        let mut open: Vec<_> = state["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| t["project_id"] == project_id && t["completed_at"].is_null())
            .map(|t| (t["content"].as_str().unwrap(), t["due_date"].as_str()))
            .collect();
        open.sort();
        assert_eq!(open, [("Bread", None), ("Water", Some("2027-01-06"))]);
    }
}
