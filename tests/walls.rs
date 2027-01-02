//! Wall displays: what they show, and who gets to see that.

mod common;

use common::{Client, id, server, token};
use serde_json::{Value, json};

const NONE: Value = Value::Null;

fn input(projects: Value) -> Value {
    json!({ "name": "Kitchen", "theme": "auto", "clock": "24", "project_ids": projects })
}

async fn display(owner: &mut Client<'_>, projects: Value) -> (String, String) {
    let display = owner.ok("POST", "/me/walls", input(projects)).await;
    (id(&display), format!("/wall/{}", token(&display)))
}

fn shown(view: &Value) -> Vec<(&str, Option<&str>)> {
    let people = &view["people"];
    let mut tasks: Vec<_> = (view["tasks"].as_array().unwrap().iter())
        .map(|task| {
            let person = task["person"].as_u64();
            (
                task["content"].as_str().unwrap(),
                person.map(|i| people[i as usize].as_str().unwrap()),
            )
        })
        .collect();
    tasks.sort();
    tasks
}

#[tokio::test]
async fn shows_who_does_what() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", NONE).await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    let bob_id = id(&bob.state().await["user"]);
    let home = anna.project("Home").await;
    let members = format!("/projects/{home}/members");
    let bob_too = json!({ "email": "bob@example.com" });
    anna.ok("POST", &members, bob_too).await;
    let secret = anna.project("Surprise").await;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    for (content, project, assignee, due) in [
        ("Cook", &home, Some(&bob_id), Some(&today)),
        ("Bins", &home, None, Some(&today)),
        ("Some day", &home, None, None),
        ("Next year", &home, None, Some(&"2099-01-01".to_owned())),
        ("Gift", &secret, None, Some(&today)),
    ] {
        let task = json!({ "content": content, "project_id": project, "assignee_id": assignee, "due_date": due });
        anna.task(task).await;
    }
    let bobs = json!({ "content": "Private", "due_date": today });
    bob.task(bobs).await;

    let (_, all) = display(&mut anna, NONE).await;
    let mut screen = server.client();
    let view = screen.ok("GET", &all, NONE).await;
    // What is only Anna's is up to her.
    let expected = [
        ("Bins", None),
        ("Cook", Some("bob")),
        ("Gift", Some("anna")),
    ];
    assert_eq!(shown(&view), expected);
    let text = view.to_string();
    assert!(!text.contains("example.com") && !text.contains(&bob_id));

    let (id, some) = display(&mut anna, json!([home])).await;
    let view = screen.ok("GET", &some, NONE).await;
    assert_eq!(shown(&view), expected[..2]);
    assert!(!view.to_string().contains("Surprise"));

    // It only looks.
    for method in ["POST", "PATCH", "DELETE"] {
        screen.err(method, &some, json!({}), 405).await;
    }
    let path = format!("/me/walls/{id}");
    anna.ok("PUT", &path, input(json!([secret]))).await;
    let view = screen.ok("GET", &some, NONE).await;
    assert_eq!(shown(&view), expected[2..]);
    // Projects that are archived or gone disappear.
    anna.ok("DELETE", &format!("/projects/{secret}"), NONE)
        .await;
    let view = screen.ok("GET", &some, NONE).await;
    assert_eq!(shown(&view), []);
}

#[tokio::test]
async fn belongs_to_one_person() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", NONE).await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    let bob_id = id(&bob.state().await["user"]);
    let private = anna.project("Private").await;
    let shared = anna.project("Shared").await;
    let members = format!("/projects/{shared}/members");
    anna.ok("POST", &members, json!({ "email": "bob@example.com" }))
        .await;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let task = json!({ "content": "Cook", "project_id": shared, "due_date": today });
    anna.task(task).await;

    bob.err("POST", "/me/walls", input(json!([private])), 404)
        .await;
    for bad in [
        input(json!([])),
        json!({ "name": "", "theme": "auto", "clock": "24" }),
        json!({ "name": "a", "theme": "pink", "clock": "24" }),
        json!({ "name": "a", "theme": "auto", "clock": "25" }),
    ] {
        bob.err("POST", "/me/walls", bad, 400).await;
    }
    let (wall, path) = display(&mut bob, json!([shared])).await;
    let manage = format!("/me/walls/{wall}");
    anna.err("PUT", &manage, input(NONE), 404).await;
    anna.ok("DELETE", &manage, NONE).await;
    assert_eq!(anna.ok("GET", "/me/walls", NONE).await, json!([]));

    let mut screen = server.client();
    assert_eq!(shown(&screen.ok("GET", &path, NONE).await).len(), 1);
    // Bob is no longer part of it, so neither is his display.
    anna.ok("DELETE", &format!("{members}/{bob_id}"), NONE)
        .await;
    assert_eq!(shown(&screen.ok("GET", &path, NONE).await).len(), 0);
    let account = format!("/admin/users/{bob_id}");
    anna.ok("PATCH", &account, json!({ "disabled": true }))
        .await;
    screen.err("GET", &path, NONE, 404).await;
    screen
        .err("GET", &format!("{path}/events"), NONE, 404)
        .await;
    screen.err("GET", "/wall/nonsense", NONE, 404).await;
}

#[tokio::test]
async fn can_be_removed_with_a_new_password() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let (_, path) = display(&mut anna, NONE).await;
    let (other, second) = display(&mut anna, NONE).await;
    let mut screen = server.client();
    screen.ok("GET", &second, NONE).await;
    anna.ok("DELETE", &format!("/me/walls/{other}"), NONE).await;
    screen.err("GET", &second, NONE, 404).await;
    let change = |revoke| json!({ "current": "correct horse", "password": "correct horse", "revoke_keys": revoke });
    anna.ok("POST", "/me/password", change(false)).await;
    screen.ok("GET", &path, NONE).await;
    anna.ok("POST", "/me/password", change(true)).await;
    screen.err("GET", &path, NONE, 404).await;
}

#[tokio::test]
async fn shows_only_some_labels() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let home = anna.project("Home").await;
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    for (content, labels) in [
        ("Cook", json!(["kitchen", "secret-label"])),
        ("Mow", json!(["garden"])),
        ("Private", json!(["health"])),
        ("Plain", json!([])),
    ] {
        let task =
            json!({ "content": content, "project_id": home, "labels": labels, "due_date": today });
        anna.task(task).await;
    }
    let mut chosen = input(NONE);
    chosen["group_by"] = json!("label");
    chosen["labels"] = json!(["@kitchen", "garden"]);
    let display = anna.ok("POST", "/me/walls", chosen.clone()).await;
    assert_eq!(display["labels"], json!(["garden", "kitchen"]));
    assert_eq!(display["group_by"], "label");
    let path = format!("/wall/{}", token(&display));
    let mut screen = server.client();
    anna.project("Surprise").await;
    let names = |view: &Value| -> Vec<String> {
        let tasks = shown(view).into_iter();
        tasks.map(|(content, _)| content.to_owned()).collect()
    };
    let view = screen.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Cook", "Mow"]);
    // Nor what else is on them.
    assert!(!view.to_string().contains("secret-label"), "{view}");
    assert!(!view.to_string().contains("Surprise"), "{view}");

    let rename =
        json!({ "name": "yard", "previous": "garden", "color": "green", "favorite": false });
    anna.ok("PUT", "/labels", rename).await;
    let view = screen.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Cook", "Mow"]);
    assert_eq!(view["label_colors"], json!({ "yard": "green" }));

    // Also when someone else in the project does that.
    let path_of = format!("/projects/{home}/invites");
    let invite = anna
        .ok("POST", &path_of, json!({ "allow_signup": true }))
        .await;
    let mut ben = server.register("ben", Some(&token(&invite))).await;
    let rename =
        json!({ "name": "cooking", "previous": "kitchen", "color": "red", "favorite": false });
    let own = json!({ "name": "kitchen", "color": "blue", "favorite": true });
    anna.ok("PUT", "/labels", own).await;
    ben.ok("PUT", "/labels", rename).await;
    let view = screen.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Cook", "Mow"]);
    // With the color that Anna chose for it.
    let state = anna.ok("GET", "/state", NONE).await;
    let labels = state["labels"].as_array().unwrap();
    let renamed = labels.iter().find(|l| l["name"] == "cooking").unwrap();
    assert_eq!(
        (&renamed["color"], &renamed["favorite"]),
        (&json!("blue"), &json!(true))
    );
    assert!(!labels.iter().any(|l| l["name"] == "kitchen"));

    // But never to show tasks that the other one can't see.
    let own = anna.project("Own").await;
    let task =
        json!({ "content": "Pills", "project_id": own, "labels": ["medical"], "due_date": today });
    anna.task(task).await;
    let rename =
        json!({ "name": "medical", "previous": "cooking", "color": "red", "favorite": false });
    ben.ok("PUT", "/labels", rename).await;
    let view = screen.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), ["Mow"]);

    // Without its labels it shows nothing, instead of everything.
    for name in ["yard", "cooking"] {
        anna.ok("DELETE", "/labels", json!({ "name": name })).await;
    }
    let view = screen.ok("GET", &path, NONE).await;
    assert_eq!(names(&view), Vec::<String>::new());

    chosen["labels"] = json!([]);
    let manage = format!("/me/walls/{}", id(&display));
    anna.ok("PUT", &manage, chosen.clone()).await;
    let view = screen.ok("GET", &path, NONE).await;
    assert_eq!(names(&view).len(), 5);
    chosen["group_by"] = json!("mood");
    anna.err("PUT", &manage, chosen, 400).await;
}

#[tokio::test]
async fn keeps_its_time_zone() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let travel = async |anna: &mut Client<'_>, zone: &str| {
        let settings = json!({ "settings": { "timezone": zone } });
        anna.ok("PATCH", "/me", settings).await;
    };
    // From before the app told where she is.
    let (_, early) = display(&mut anna, NONE).await;
    travel(&mut anna, "Europe/Amsterdam").await;
    let (id, path) = display(&mut anna, NONE).await;
    let mut screen = server.client();
    let mut zone = async |path: &str| screen.ok("GET", path, NONE).await["timezone"].clone();
    assert_eq!(zone(&early).await, "Europe/Amsterdam");
    travel(&mut anna, "Asia/Tokyo").await;
    assert_eq!(zone(&early).await, "Europe/Amsterdam");
    assert_eq!(zone(&path).await, "Europe/Amsterdam");
    // Apps that don't know about it leave it alone.
    let own = format!("/me/walls/{id}");
    anna.ok("PUT", &own, input(NONE)).await;
    assert_eq!(zone(&path).await, "Europe/Amsterdam");
    let mut moved = input(NONE);
    moved["timezone"] = json!("America/New_York");
    anna.ok("PUT", &own, moved.clone()).await;
    assert_eq!(zone(&path).await, "America/New_York");
    moved["timezone"] = json!("Mars/Base");
    anna.err("PUT", &own, moved, 400).await;
}
