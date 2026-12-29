//! What happened to tasks, and who gets to see that.

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::{Client, id, server, token};
use serde_json::{Value, json};
use tower::ServiceExt;

const NONE: Value = Value::Null;

async fn all(client: &mut Client<'_>, path: &str) -> Vec<Value> {
    let page = client.ok("GET", path, NONE).await;
    page["items"].as_array().unwrap().clone()
}

/// Who did what, the latest first.
fn brief(entries: &[Value]) -> Vec<String> {
    let entries = entries.iter().map(|entry| {
        let name = entry["user"]["name"].as_str().unwrap_or("-");
        let (kind, content) = (&entry["kind"], &entry["content"]);
        format!(
            "{name} {} {}",
            kind.as_str().unwrap(),
            content.as_str().unwrap()
        )
    });
    entries.collect()
}

async fn of(client: &mut Client<'_>, task: &str) -> Vec<Value> {
    all(client, &format!("/tasks/{task}/activity")).await
}

/// Let someone else in on a project.
async fn join(anna: &mut Client<'_>, bob: &mut Client<'_>, project: &str) {
    let invite = anna
        .ok("POST", &format!("/projects/{project}/invites"), NONE)
        .await;
    let path = format!("/invites/{}/accept", token(&invite));
    bob.ok("POST", &path, NONE).await;
}

async fn newcomer<'a>(anna: &mut Client<'a>, name: &str) -> Client<'a> {
    let invite = anna.ok("POST", "/invites", NONE).await;
    anna.server.register(name, Some(&token(&invite))).await
}

#[tokio::test]
async fn follows_a_task() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut bob = newcomer(&mut anna, "bob").await;
    let project = anna.project("Home").await;
    join(&mut anna, &mut bob, &project).await;
    let a = id(&anna.state().await["user"]);

    let task = anna
        .task(json!({ "content": "Paint", "project_id": project }))
        .await;
    let path = format!("/tasks/{task}");
    // Edits right after each other are one.
    bob.ok(
        "PATCH",
        &path,
        json!({ "due_date": "2027-01-05", "priority": 1 }),
    )
    .await;
    bob.ok("PATCH", &path, json!({ "due_date": "2027-01-07", "priority": 4, "description": "Secret plan", "assignee_id": a, "labels": ["home"] })).await;
    let entries = of(&mut anna, &task).await;
    assert_eq!(brief(&entries), ["bob changed Paint", "anna added Paint"]);
    let none = json!({ "due_date": null, "due_time": null, "recurrence": null });
    let due = json!({ "due_date": "2027-01-07", "due_time": null, "recurrence": null });
    assert_eq!(
        entries[0]["changes"],
        json!({ "due": { "from": none, "to": due }, "description": true, "labels": { "from": [], "to": ["home"] },
            "assignee": { "from": null, "to": { "id": a, "name": "anna" } } })
    );
    // Someone else starts a new one. Changing it back leaves nothing.
    anna.ok("PATCH", &path, json!({ "content": "Paint door" }))
        .await;
    assert_eq!(of(&mut anna, &task).await.len(), 3);
    anna.ok("PATCH", &path, json!({ "content": "Paint" })).await;
    assert_eq!(of(&mut anna, &task).await.len(), 2);

    // Undoing right away does too, later by someone else doesn't.
    let done = json!({ "today": "2027-01-07", "due_date": "2027-01-07" });
    bob.ok("POST", &format!("{path}/complete"), done.clone())
        .await;
    assert_eq!(brief(&of(&mut anna, &task).await)[0], "bob completed Paint");
    bob.ok("POST", &format!("{path}/reopen"), NONE).await;
    assert_eq!(of(&mut anna, &task).await.len(), 2);
    bob.ok("POST", &format!("{path}/complete"), done).await;
    anna.ok("POST", &format!("{path}/reopen"), NONE).await;
    anna.ok(
        "POST",
        &format!("{path}/comments"),
        json!({ "content": "Not dry" }),
    )
    .await;
    let entries = of(&mut anna, &task).await;
    assert_eq!(
        brief(&entries)[..3],
        [
            "anna commented Paint",
            "anna reopened Paint",
            "bob completed Paint"
        ]
    );
    assert!(!json!(entries).to_string().contains("Not dry"));

    // The same with deleting.
    anna.ok("DELETE", &path, NONE).await;
    let entries = of(&mut anna, &task).await;
    assert_eq!(brief(&entries)[0], "anna deleted Paint");
    assert_eq!(entries[0]["task"], "trash");
    anna.ok("POST", &format!("{path}/restore"), NONE).await;
    assert_eq!(
        brief(&of(&mut anna, &task).await)[0],
        "anna commented Paint"
    );
    anna.ok("DELETE", &path, NONE).await;
    bob.ok("POST", &format!("{path}/restore"), NONE).await;
    let entries = of(&mut anna, &task).await;
    assert_eq!(
        brief(&entries)[..2],
        ["bob restored Paint", "anna deleted Paint"]
    );
    assert_eq!(entries[0]["task"], "open");

    // Everything, by person and in pages.
    let whole = all(&mut anna, "/activity").await;
    assert_eq!(whole.len(), 7);
    let b = id(&bob.state().await["user"]);
    let by_bob = all(
        &mut anna,
        &format!("/activity?user_id={b}&project_id={project}"),
    )
    .await;
    assert_eq!(by_bob.len(), 3);
    let mut paged = vec![];
    let mut path_to = "/activity?limit=3".to_owned();
    loop {
        let page = anna.ok("GET", &path_to, NONE).await;
        paged.extend(page["items"].as_array().unwrap().clone());
        let Some(cursor) = page["next_cursor"].as_str() else {
            break;
        };
        path_to = format!("/activity?limit=3&cursor={cursor}");
    }
    assert_eq!(paged, whole);
    anna.err("GET", "/activity?cursor=x", NONE, 400).await;

    // Gone for good.
    anna.ok("DELETE", &path, NONE).await;
    anna.ok("DELETE", &format!("/trash/{task}"), NONE).await;
    assert!(of(&mut anna, &task).await.is_empty());
    assert!(all(&mut bob, "/activity").await.is_empty());
}

#[tokio::test]
async fn repeating_tasks_and_subtasks() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = anna
        .task(json!({ "content": "Clean", "due_date": "2027-01-05", "recurrence": "FREQ=DAILY" }))
        .await;
    let child = anna
        .task(json!({ "content": "Kitchen", "parent_id": task }))
        .await;
    let path = format!("/tasks/{task}");
    let done = json!({ "today": "2027-01-05", "due_date": "2027-01-05" });
    anna.ok(
        "POST",
        &format!("/tasks/{child}/complete"),
        json!({ "today": "2027-01-05" }),
    )
    .await;
    anna.ok("POST", &format!("{path}/complete"), done.clone())
        .await;
    // Sent again.
    anna.ok("POST", &format!("{path}/complete"), done).await;
    let entries = of(&mut anna, &task).await;
    assert_eq!(
        brief(&entries),
        ["anna completed Clean", "anna added Clean"]
    );
    assert_eq!(entries[0]["changes"]["due"]["to"]["due_date"], "2027-01-06");
    // Starting over isn't something that someone did.
    assert_eq!(
        brief(&of(&mut anna, &child).await),
        ["anna completed Kitchen", "anna added Kitchen"]
    );
    anna.ok("POST", &format!("{path}/reopen?due_date=2027-01-05"), NONE)
        .await;
    assert_eq!(brief(&of(&mut anna, &task).await), ["anna added Clean"]);

    // Subtasks only have it in their own history.
    anna.ok("PATCH", &path, json!({ "recurrence": null })).await;
    anna.ok(
        "POST",
        &format!("{path}/complete"),
        json!({ "today": "2027-01-05" }),
    )
    .await;
    anna.ok("DELETE", &path, NONE).await;
    assert_eq!(
        brief(&all(&mut anna, "/activity").await)[..2],
        ["anna deleted Clean", "anna completed Clean"]
    );
    assert_eq!(
        brief(&of(&mut anna, &child).await)[0],
        "anna deleted Kitchen"
    );
    anna.ok("DELETE", "/trash", NONE).await;
    assert!(of(&mut anna, &child).await.is_empty());
}

#[tokio::test]
async fn keeps_private_projects_private() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut bob = newcomer(&mut anna, "bob").await;
    let secret = anna.project("Secret").await;
    let shared = anna.project("Shared").await;
    join(&mut anna, &mut bob, &shared).await;
    let section = id(&anna
        .ok(
            "POST",
            &format!("/projects/{secret}/sections"),
            json!({ "name": "Hidden" }),
        )
        .await);
    let task = anna
        .task(json!({ "content": "Surprise party", "project_id": secret, "section_id": section }))
        .await;
    let path = format!("/tasks/{task}");
    assert!(all(&mut bob, "/activity").await.is_empty());
    assert!(of(&mut bob, &task).await.is_empty());
    bob.err("GET", &format!("/activity?project_id={secret}"), NONE, 404)
        .await;

    anna.ok(
        "PATCH",
        &path,
        json!({ "content": "Party", "project_id": shared }),
    )
    .await;
    let seen = of(&mut bob, &task).await;
    assert_eq!(brief(&seen), ["anna moved_here Party"]);
    assert_eq!(seen[0]["changes"], json!({ "project_id": null }));
    let text = json!(all(&mut bob, "/activity").await).to_string();
    for hidden in ["Surprise", "Hidden", &secret, &section] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    // Who sees both only gets one of the two.
    let own = of(&mut anna, &task).await;
    assert_eq!(
        brief(&own),
        ["anna moved_here Party", "anna added Surprise party"]
    );
    assert_eq!(own[0]["changes"], json!({ "project_id": secret }));
    let left = all(&mut anna, &format!("/activity?project_id={secret}")).await;
    assert_eq!(brief(&left)[0], "anna moved_away Surprise party");

    // And back again, which is all that Bob gets to know.
    anna.ok("PATCH", &path, json!({ "project_id": secret }))
        .await;
    anna.ok("PATCH", &path, json!({ "content": "Private again" }))
        .await;
    let seen = of(&mut bob, &task).await;
    assert_eq!(
        brief(&seen),
        ["anna moved_away Party", "anna moved_here Party"]
    );
    assert_eq!(seen[0]["task"], "gone");
    assert_eq!(seen[0]["changes"], json!({ "project_id": null }));

    // Access ends with leaving.
    let b = id(&bob.state().await["user"]);
    anna.ok("DELETE", &format!("/projects/{shared}/members/{b}"), NONE)
        .await;
    assert!(all(&mut bob, "/activity").await.is_empty());
    assert!(of(&mut bob, &task).await.is_empty());

    // Deleting a project takes everything along.
    anna.ok("DELETE", &format!("/projects/{secret}"), NONE)
        .await;
    assert!(
        !json!(all(&mut anna, "/activity").await)
            .to_string()
            .contains("Private again")
    );
}

#[tokio::test]
async fn summarizes_an_import() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let tasks: Vec<_> = (0..60)
        .map(|i| {
            let at = 1_600_000_000_000_i64 + i;
            let done = (i == 7).then_some(1_700_000_000_000_i64);
            json!({ "task": { "content": format!("Task {i}"), "at": at }, "completed_at": done, "comments": [] })
        })
        .collect();
    let project = uuid::Uuid::now_v7().to_string();
    let import = json!({ "projects": [{ "id": project, "inbox": false, "archived": false, "name": "Old", "color": "teal", "layout": "list", "sections": [], "tasks": tasks }] });
    anna.ok("POST", "/import", import).await;
    let entries = all(&mut anna, "/activity").await;
    assert_eq!(brief(&entries), ["anna summary "]);
    assert_eq!(
        entries[0]["changes"],
        json!({ "count": 60, "what": "added" })
    );
    // Each has its own history still, from when it was really added.
    let done = anna.ok("GET", "/tasks/completed", NONE).await;
    let entries = of(&mut anna, done[0]["id"].as_str().unwrap()).await;
    assert_eq!(
        brief(&entries),
        ["anna completed Task 7", "anna added Task 7"]
    );
    assert_eq!(entries[0]["at"], 1_700_000_000_000_i64);
    assert_eq!(entries[1]["at"], 1_600_000_000_007_i64);
}

#[tokio::test]
async fn uses_the_time_of_offline_changes() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = anna.task(json!({ "content": "Call" })).await;
    let now = chrono::Utc::now().timestamp_millis();
    for (priority, at) in [
        (1, "-9000000".to_owned()),
        (2, "x".into()),
        (3, "3600000".into()),
    ] {
        let request = Request::builder()
            .method("PATCH")
            .uri(format!("/api/tasks/{task}"))
            .header(header::COOKIE, &anna.cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-wobbo-ago", at)
            .body(Body::from(json!({ "priority": priority }).to_string()))
            .unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        assert!(response.status().is_success());
    }
    let entries = of(&mut anna, &task).await;
    let times: Vec<_> = entries.iter().map(|e| e["at"].as_i64().unwrap()).collect();
    assert!(times[0] >= now && times[0] < now + 60_000, "{times:?}");
    let hour_ago = now - 3_600_000;
    assert!(
        times
            .iter()
            .any(|at| (hour_ago..hour_ago + 60_000).contains(at)),
        "{times:?}"
    );
}

#[tokio::test]
async fn says_what_guests_do() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let plants = json!({ "content": "Plants", "project_id": project, "due_date": "2027-01-05", "recurrence": "FREQ=DAILY" });
    let plants = anna.task(plants).await;
    let can =
        json!({ "name": "Sitter", "view": true, "add": true, "change": true, "complete": true });
    let link = anna
        .ok("POST", &format!("/projects/{project}/links"), can)
        .await;
    let path = format!("/shared/{}", token(&link));
    let mut guest = server.client();
    let soil = json!({ "content": "Buy soil", "guest_name": "Sam" });
    guest.ok("POST", &format!("{path}/tasks"), soil).await;
    let done = json!({ "due_date": "2027-01-05", "by": "Sam" });
    let complete = format!("{path}/tasks/{plants}/complete");
    guest.ok("POST", &complete, done.clone()).await;
    let edit = json!({ "priority": 1 });
    guest
        .ok("PATCH", &format!("{path}/tasks/{plants}"), edit)
        .await;
    let entries = of(&mut anna, &plants).await;
    assert_eq!(
        brief(&entries),
        [
            "A guest changed Plants",
            "Sam (guest) completed Plants",
            "anna added Plants"
        ]
    );
    assert_eq!(entries[1]["changes"]["due"]["to"]["due_date"], "2027-01-06");
    let entries = all(&mut anna, "/activity").await;
    assert!(brief(&entries).contains(&"Sam (guest) added Buy soil".to_owned()));

    // Undone, which the guest can only do for what they did themselves.
    let mut back = done;
    back["by"] = json!("Sam");
    guest
        .ok("POST", &format!("{path}/tasks/{plants}/reopen"), back)
        .await;
    assert_eq!(
        brief(&of(&mut anna, &plants).await),
        ["A guest changed Plants", "anna added Plants"]
    );
    // Removing the link changes nothing about that.
    guest
        .ok("POST", &complete, json!({ "due_date": "2027-01-05" }))
        .await;
    let link = id(&link);
    anna.ok("DELETE", &format!("/links/{link}"), NONE).await;
    assert_eq!(of(&mut anna, &plants).await.len(), 3);
}
