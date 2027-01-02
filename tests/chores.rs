//! Repeating roughly every so often, and taking turns.

mod common;

use common::{Client, id, server, token};
use serde_json::{Value, json};

const FLEX: &str = "FREQ=WEEKLY;INTERVAL=2;FLEX=1";

async fn user_id(client: &mut Client<'_>) -> String {
    id(&client.state().await["user"])
}

/// Three people in a project. Returns its ID and theirs.
macro_rules! household {
    ($server:ident, $anna:ident, $bob:ident, $cleo:ident, $project:ident, $people:ident) => {
        let $server = server().await;
        let mut $anna = $server.register("anna", None).await;
        let $project = $anna.project("Home").await;
        let mut others = vec![];
        for name in ["bob", "cleo"] {
            let invite = $anna
                .ok(
                    "POST",
                    &format!("/projects/{}/invites", $project),
                    Value::Null,
                )
                .await;
            let invite = token(&invite);
            let mut client = $server.register(name, Some(&invite)).await;
            client
                .call("POST", &format!("/invites/{invite}/accept"), Value::Null)
                .await;
            others.push(client);
        }
        #[allow(unused_mut, unused_variables)]
        let mut $cleo = others.pop().unwrap();
        #[allow(unused_mut, unused_variables)]
        let mut $bob = others.pop().unwrap();
        let $people = [
            user_id(&mut $anna).await,
            user_id(&mut $bob).await,
            user_id(&mut $cleo).await,
        ];
    };
}

fn daily(project: &str, turns: &[&String]) -> Value {
    json!({ "content": "Dishes", "project_id": project, "due_date": "2027-01-05", "recurrence": "FREQ=DAILY", "turns": turns })
}

fn complete(date: &str) -> Value {
    json!({ "today": date, "due_date": date })
}

#[tokio::test(flavor = "multi_thread")]
async fn completing_passes_the_turn_on_once() {
    household!(server, anna, bob, cleo, project, people);
    let [a, b, c] = &people;
    let task = anna.task(daily(&project, &[b, a, c])).await;
    let path = format!("/tasks/{task}");
    let assignee =
        async |client: &mut Client| client.find(&task).await.unwrap()["assignee_id"].clone();
    // Someone has to start.
    assert_eq!(assignee(&mut anna).await, json!(b));

    // Cleo does it for Bob, after which it's still Anna's turn. Bob did it too,
    // while he was offline.
    let done = format!("{path}/complete");
    cleo.ok("POST", &done, complete("2027-01-05")).await;
    cleo.ok("POST", &done, complete("2027-01-05")).await;
    bob.ok("POST", &done, complete("2027-01-05")).await;
    assert_eq!(assignee(&mut anna).await, json!(a));
    anna.ok("POST", &done, complete("2027-01-06")).await;
    assert_eq!(assignee(&mut anna).await, json!(c));
    cleo.ok("POST", &done, complete("2027-01-07")).await;
    assert_eq!(assignee(&mut anna).await, json!(b));

    // Undo, also when that is sent twice.
    let undo = format!("{path}/reopen?due_date=2027-01-07");
    for _ in 0..2 {
        cleo.ok("POST", &undo, json!({ "assignee_id": c })).await;
        let found = anna.find(&task).await.unwrap();
        assert_eq!(found["assignee_id"], json!(c));
        assert_eq!(found["due_date"], "2027-01-07");
        assert_eq!(found["turns"], json!([b, a, c]));
    }

    // Not when someone went on with the next one, which stays done.
    cleo.ok("POST", &done, complete("2027-01-07")).await;
    bob.ok("POST", &done, complete("2027-01-08")).await;
    cleo.ok("POST", &undo, json!({ "assignee_id": c })).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["due_date"], "2027-01-09");
    let undo = format!("{path}/reopen?due_date=2027-01-08");
    bob.ok("POST", &undo, json!({})).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["due_date"], "2027-01-08");
    let back = json!({ "due_date": "2027-01-07", "assignee_id": c });
    anna.ok("PATCH", &path, back).await;

    // Someone who takes no part is only for once.
    anna.ok("PATCH", &path, json!({ "turns": [a, b] })).await;
    assert_eq!(assignee(&mut anna).await, json!(a));
    anna.ok("PATCH", &path, json!({ "assignee_id": c })).await;
    cleo.ok("POST", &done, complete("2027-01-07")).await;
    assert_eq!(assignee(&mut anna).await, json!(a));
}

#[tokio::test(flavor = "multi_thread")]
async fn turns_are_for_members() {
    household!(server, anna, bob, cleo, project, people);
    let [a, b, c] = &people;
    let unknown = uuid::Uuid::new_v4().to_string();
    // Alone or twice the same person means no turns.
    let task = anna.task(daily(&project, &[a, a])).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["turns"], json!([]));
    assert_eq!(found["assignee_id"], Value::Null);

    // Whoever is next takes over from someone who leaves.
    let path = format!("/tasks/{task}");
    anna.err("PATCH", &path, json!({ "turns": [a, unknown] }), 400)
        .await;
    anna.ok(
        "PATCH",
        &path,
        json!({ "turns": [a, b, c], "assignee_id": b }),
    )
    .await;
    bob.ok(
        "DELETE",
        &format!("/projects/{project}/members/{b}"),
        Value::Null,
    )
    .await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["turns"], json!([a, c]));
    assert_eq!(found["assignee_id"], json!(c));

    // From the trash, in a project that others left since.
    anna.ok("DELETE", &path, Value::Null).await;
    anna.ok(
        "DELETE",
        &format!("/projects/{project}/members/{c}"),
        Value::Null,
    )
    .await;
    anna.ok("POST", &format!("{path}/restore"), Value::Null)
        .await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["turns"], json!([]));
    assert_eq!(found["assignee_id"], Value::Null);

    // Moving to a project that isn't shared.
    let task = anna.task(daily(&project, &[])).await;
    let other = anna.project("Mine").await;
    let found = anna
        .ok(
            "PATCH",
            &format!("/tasks/{task}"),
            json!({ "project_id": other }),
        )
        .await;
    assert_eq!(found["turns"], json!([]));
}

#[tokio::test(flavor = "multi_thread")]
async fn moving_keeps_turns_of_those_who_are_there() {
    household!(server, anna, bob, cleo, project, people);
    let [a, b, _] = &people;
    let other = anna.project("Mine").await;
    let task = anna.task(daily(&project, &[b, a])).await;
    let found = anna
        .ok(
            "PATCH",
            &format!("/tasks/{task}"),
            json!({ "project_id": other }),
        )
        .await;
    assert_eq!(found["turns"], json!([]));
    assert_eq!(found["assignee_id"], Value::Null);
    assert!(bob.find(&task).await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn flexible_tasks_start_over_when_done() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let new = json!({ "content": "Oven", "due_date": "2027-01-20", "recurrence": FLEX });
    let task = anna.task(new).await;
    let path = format!("/tasks/{task}");
    assert_eq!(anna.find(&task).await.unwrap()["last_done_at"], Value::Null);
    let mut due = "2027-01-20".to_owned();
    // Early, on a day that would end up at the same date, and late.
    for (today, expected) in [
        ("2027-01-10", "2027-01-24"),
        ("2027-01-10", "2027-01-25"),
        ("2027-03-01", "2027-03-15"),
    ] {
        let body = json!({ "today": today, "due_date": if expected == "2027-01-25" { "2027-01-24" } else { &due } });
        anna.ok("POST", &format!("{path}/complete"), body.clone())
            .await;
        anna.ok("POST", &format!("{path}/complete"), body).await;
        let found = anna.find(&task).await.unwrap();
        assert_eq!(found["due_date"], expected);
        assert!(found["last_done_at"].is_i64());
        due = expected.to_owned();
    }
    let before = anna.find(&task).await.unwrap()["last_done_at"].clone();
    // Taking it back also takes back when it was last done.
    for date in ["2027-01-25", "2027-01-24", "2027-01-20"] {
        anna.ok("POST", &format!("{path}/reopen?due_date={date}"), json!({}))
            .await;
        assert_eq!(anna.find(&task).await.unwrap()["due_date"], date);
    }
    assert!(before.is_i64());
    assert_eq!(anna.find(&task).await.unwrap()["last_done_at"], Value::Null);

    // Done long before its date, so the next one is earlier than that.
    for (today, expected) in [("2027-01-02", "2027-01-16"), ("2027-01-03", "2027-01-17")] {
        let due = anna.find(&task).await.unwrap()["due_date"].clone();
        let body = json!({ "today": today, "due_date": due });
        anna.ok("POST", &format!("{path}/complete"), body).await;
        assert_eq!(anna.find(&task).await.unwrap()["due_date"], expected);
    }
    let back = format!("{path}/reopen?due_date=2027-01-16");
    anna.ok("POST", &back, json!({})).await;
    assert_eq!(anna.find(&task).await.unwrap()["due_date"], "2027-01-16");

    for rule in ["FREQ=WEEKLY;BYDAY=MO;FLEX=1", "FLEX=1"] {
        anna.err("PATCH", &path, json!({ "recurrence": rule }), 400)
            .await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn skips_who_cannot_sign_in() {
    household!(server, anna, bob, cleo, project, people);
    let [a, b, c] = &people;
    let task = json!({ "assignee_id": a });
    let mut body = daily(&project, &[a, b, c]);
    body["assignee_id"] = task["assignee_id"].clone();
    let task = anna.task(body).await;
    let mut body = daily(&project, &[a, b, c]);
    body["assignee_id"] = json!(b);
    let other = anna.task(body).await;
    let path = format!("/admin/users/{b}");
    anna.ok("PATCH", &path, json!({ "disabled": true })).await;
    let members = anna.state().await["members"][&project].clone();
    let disabled = members
        .as_array()
        .unwrap()
        .iter()
        .filter(|member| member["disabled"] == true);
    assert_eq!(
        disabled.map(id).collect::<Vec<_>>(),
        std::slice::from_ref(b)
    );
    anna.ok(
        "POST",
        &format!("/tasks/{task}/complete"),
        complete("2027-01-05"),
    )
    .await;
    let after = anna.find(&task).await.unwrap();
    assert_eq!(after["assignee_id"], *c);
    // Bob may come back.
    assert_eq!(after["turns"], json!([a, b, c]));
    // Also when it was Bob's turn already.
    let done = complete("2027-01-05");
    anna.ok("POST", &format!("/tasks/{other}/complete"), done)
        .await;
    assert_eq!(anna.find(&other).await.unwrap()["assignee_id"], *c);
}

/// What was done offline arrives later than what others did.
#[tokio::test(flavor = "multi_thread")]
async fn late_changes_respect_what_others_did() {
    household!(server, anna, bob, cleo, project, people);
    let [a, b, c] = &people;
    let path = format!("/tasks/{}", anna.task(daily(&project, &[])).await);

    // Bob did it for real. Anna only tapped it by accident, and took that back.
    bob.ok("POST", &format!("{path}/complete"), complete("2027-01-05"))
        .await;
    anna.ok("POST", &format!("{path}/complete"), complete("2027-01-05"))
        .await;
    let undo = format!("{path}/reopen?due_date=2027-01-05&own=true");
    anna.ok("POST", &undo, json!({})).await;
    assert_eq!(anna.state().await["tasks"][0]["due_date"], "2027-01-06");
    // That works for Bob.
    bob.ok("POST", &undo, json!({})).await;
    assert_eq!(anna.state().await["tasks"][0]["due_date"], "2027-01-05");

    // Nobody did it, it's on another day now.
    bob.ok("PATCH", &path, json!({ "due_date": "2027-01-07" }))
        .await;
    let (status, body) = anna
        .call("POST", &format!("{path}/complete"), complete("2027-01-05"))
        .await;
    assert_eq!(status, 409, "{body}");

    // The same without repeating.
    let once = json!({ "content": "Lamp", "project_id": project });
    let path = format!("/tasks/{}", anna.task(once).await);
    let (done, undo) = (
        format!("{path}/complete"),
        format!("{path}/reopen?own=true"),
    );
    bob.ok("POST", &done, json!({ "today": "2027-01-05" }))
        .await;
    anna.ok("POST", &undo, Value::Null).await;
    assert!(anna.ok("GET", &path, Value::Null).await["completed_at"].is_i64());
    bob.ok("POST", &undo, Value::Null).await;
    assert!(anna.ok("GET", &path, Value::Null).await["completed_at"].is_null());

    // Nor what was done along with the task that it's part of.
    let shed = anna
        .task(json!({ "content": "Shed", "project_id": project }))
        .await;
    let roof = anna
        .task(json!({ "content": "Roof", "project_id": project, "parent_id": shed }))
        .await;
    let today = json!({ "today": "2027-01-05" });
    bob.ok("POST", &format!("/tasks/{shed}/complete"), today)
        .await;
    anna.ok(
        "POST",
        &format!("/tasks/{roof}/reopen?own=true"),
        Value::Null,
    )
    .await;
    let task = anna.ok("GET", &format!("/tasks/{shed}"), Value::Null).await;
    assert!(task["completed_at"].is_i64());

    // Cleo left before these arrived.
    anna.ok(
        "DELETE",
        &format!("/projects/{project}/members/{c}"),
        Value::Null,
    )
    .await;
    let task = anna.task(daily(&project, &[c, b, a])).await;
    let state = anna.state().await;
    let tasks = state["tasks"].as_array().unwrap();
    let task = tasks.iter().find(|each| each["id"] == task).unwrap();
    assert_eq!(task["turns"], json!([b, a]));
    let (id, gone) = (
        uuid::Uuid::now_v7().to_string(),
        uuid::Uuid::now_v7().to_string(),
    );
    let fields = json!({ "id": id, "content": "Sweep", "section_id": gone, "recurrence": "FREQ=DAILY", "due_date": "2027-01-05", "turns": [c, a] });
    let body = json!({ "project_id": project, "sections": [], "tasks": [fields] });
    anna.ok("POST", "/templates/use", body).await;

    // Undoing leaves what Bob did for the same day before.
    let path = format!("/tasks/{}", anna.task(daily(&project, &[])).await);
    let undo = format!("{path}/reopen?due_date=2027-01-05&own=true");
    let count = async |bob: &mut Client<'_>| {
        let file = bob.ok("GET", "/export", Value::Null).await;
        file.to_string().matches("2027-01-05").count()
    };
    bob.ok("POST", &format!("{path}/complete"), complete("2027-01-05"))
        .await;
    bob.ok("PATCH", &path, json!({ "due_date": "2027-01-05" }))
        .await;
    let before = count(&mut bob).await;
    anna.ok("POST", &format!("{path}/complete"), complete("2027-01-05"))
        .await;
    anna.ok("POST", &undo, json!({})).await;
    let task = anna.ok("GET", &path, Value::Null).await;
    assert_eq!(task["due_date"], "2027-01-05");
    assert_eq!(count(&mut bob).await, before);
}
