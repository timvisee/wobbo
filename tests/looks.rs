//! How projects look.

mod common;

use axum::{body::Body, http::Request};
use base64::{Engine, prelude::BASE64_STANDARD};
use common::{Client, id, server, token};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

const NONE: Value = Value::Null;

fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Just enough of a JPEG, with some bytes for the picture itself.
fn jpeg(width: u16, bytes: usize) -> Vec<u8> {
    let [w1, w2] = width.to_be_bytes();
    let mut data = vec![0xff, 0xd8, 0xff, 0xc0, 0, 8, 8, 0, 100, w1, w2, 1];
    data.extend([0xff, 0xda, 0, 2]);
    data.extend(vec![7; bytes]);
    data.extend([0xff, 0xd9]);
    data
}
fn picture() -> String {
    BASE64_STANDARD.encode(jpeg(1600, 1000))
}

async fn look(client: &mut Client<'_>, project: &str) -> Value {
    let state = client.state().await;
    let projects = state["projects"].as_array().unwrap();
    projects.iter().find(|p| p["id"] == project).unwrap()["look"].clone()
}

#[tokio::test]
async fn everyone_sees_what_the_owner_chose() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}/look");
    assert_eq!(look(&mut anna, &project).await, NONE);

    let invite = anna
        .ok("POST", &format!("/projects/{project}/invites"), NONE)
        .await;
    let invite = token(&invite);
    let mut bob = server.register("bob", Some(&invite)).await;
    bob.call("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;

    let body = json!({ "look": { "tint": "teal", "header": "hills", "emoji": "🏡", "later": 1 } });
    anna.ok("PUT", &path, body.clone()).await;
    anna.ok("PUT", &path, body.clone()).await;
    let seen = look(&mut bob, &project).await;
    assert_eq!(seen["tint"], "teal");
    assert_eq!(seen["header"], "hills");
    assert_eq!(seen["emoji"], "🏡");
    bob.err("PUT", &path, body, 403).await;

    // Your own inbox can have one too.
    let state = anna.state().await;
    let inbox = state["projects"].as_array().unwrap();
    let inbox = id(inbox.iter().find(|p| p["is_inbox"] == true).unwrap());
    let body = json!({ "look": { "tint": "blue" } });
    anna.ok("PUT", &format!("/projects/{inbox}/look"), body.clone())
        .await;
    bob.err("PUT", &format!("/projects/{inbox}/look"), body, 404)
        .await;

    // Back to how it was.
    anna.ok("PUT", &path, json!({ "look": {} })).await;
    assert_eq!(look(&mut bob, &project).await, NONE);
    for bad in [
        json!({ "tint": "url(x)" }),
        json!({ "header": "Hills!" }),
        json!({ "emoji": "home" }),
        json!({ "emoji": "🏡 x" }),
        json!({ "emoji": "🏡".repeat(20) }),
        json!({ "emoji": "" }),
    ] {
        anna.err("PUT", &path, json!({ "look": bad }), 400).await;
    }
}

#[tokio::test]
async fn pictures_are_checked_and_private() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", json!({})).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}/look");
    let [first, second] = [new_id(), new_id()];
    let own = |id: &str| json!({ "header": "image", "image": id, "position": 130 });
    let at = |id: &str| format!("/projects/{project}/images/{id}");

    // Without the picture itself.
    anna.err("PUT", &path, json!({ "look": own(&first) }), 400)
        .await;
    let mut camera = vec![0xff, 0xd8, 0xff, 0xe1, 0, 4, 1, 1];
    camera.extend(&jpeg(100, 10)[2..]);
    for bad in [
        b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec(),
        b"\x89PNG\r\n\x1a\n".to_vec(),
        vec![],
        jpeg(100, 600_001),
        jpeg(3000, 10),
        jpeg(0, 10),
        camera,
    ] {
        let data = BASE64_STANDARD.encode(bad);
        let body = json!({ "look": own(&first), "data": data });
        anna.err("PUT", &path, body, 400).await;
    }
    let body = json!({ "look": own(&first), "data": "x".repeat(1_000_000) });
    anna.err("PUT", &path, body, 413).await;

    let body = json!({ "look": own(&first), "data": picture() });
    anna.ok("PUT", &path, body.clone()).await;
    anna.ok("PUT", &path, body).await;
    assert_eq!(look(&mut anna, &project).await["position"], 100);
    let request = Request::builder()
        .uri(format!("/api{}", at(&first)))
        .header("cookie", &anna.cookie)
        .body(Body::empty())
        .unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    let headers = response.headers().clone();
    assert_eq!(headers["content-type"], "image/jpeg");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["cache-control"], "no-store");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(bytes, jpeg(1600, 1000));

    // Not for others, also not by using it in a project of their own.
    bob.err("GET", &at(&first), NONE, 404).await;
    server.client().err("GET", &at(&first), NONE, 401).await;
    let theirs = bob.project("Own").await;
    let own_path = format!("/projects/{theirs}/look");
    let body = json!({ "look": own(&first), "data": picture() });
    bob.err("PUT", &own_path, body, 400).await;
    bob.err(
        "GET",
        &format!("/projects/{theirs}/images/{first}"),
        NONE,
        404,
    )
    .await;

    // Another part of it doesn't need the picture again. A new one replaces it.
    let mut other = own(&first);
    other["position"] = json!(20);
    anna.ok("PUT", &path, json!({ "look": other })).await;
    assert_eq!(look(&mut anna, &project).await["position"], 20);
    let body = json!({ "look": own(&second), "data": picture() });
    anna.ok("PUT", &path, body).await;
    anna.err("GET", &at(&first), NONE, 404).await;
    anna.ok("PUT", &path, json!({ "look": { "header": "waves" } }))
        .await;
    anna.err("GET", &at(&second), NONE, 404).await;
}

#[tokio::test]
async fn new_projects_can_come_with_a_look() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let [created, used, imported] = [new_id(), new_id(), new_id()];
    // Pictures don't come along.
    let look_in = json!({ "tint": "pink", "header": "image", "image": new_id(), "emoji": "🎉" });
    let project = |id: &str| json!({ "id": id, "name": "Party", "color": "pink", "layout": "list", "look": look_in });
    anna.ok("POST", "/projects", project(&created)).await;
    let body = json!({ "project": project(&used), "sections": [], "tasks": [] });
    anna.ok("POST", "/templates/use", body).await;
    let mut third = project(&imported);
    for (name, value) in [
        ("inbox", json!(false)),
        ("archived", json!(false)),
        ("sections", json!([])),
        ("tasks", json!([])),
    ] {
        third[name] = value;
    }
    anna.ok("POST", "/import", json!({ "projects": [third] }))
        .await;
    for id in [created, used, imported] {
        let look = look(&mut anna, &id).await;
        assert_eq!(look["tint"], "pink");
        assert_eq!(look["emoji"], "🎉");
        assert_eq!(look["header"], NONE);
        assert_eq!(look["image"], NONE);
    }
}

#[tokio::test]
async fn the_first_android_app_sends_null_for_what_a_look_does_not_have() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let id = new_id();
    let look_in =
        json!({ "tint": "blue", "header": null, "image": null, "position": null, "emoji": "🎉" });
    let project =
        json!({ "id": id, "name": "Trip", "color": "blue", "layout": "list", "look": look_in });
    let body = json!({ "project": project, "sections": [], "tasks": [] });
    anna.ok("POST", "/templates/use", body).await;
    assert_eq!(look(&mut anna, &id).await["emoji"], "🎉");
}

#[tokio::test]
async fn members_can_have_their_own_name_for_a_project() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}");
    let invite = anna.ok("POST", &format!("{path}/invites"), NONE).await;
    let invite = token(&invite);
    let mut bob = server.register("bob", Some(&invite)).await;
    bob.call("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;
    async fn seen(client: &mut Client<'_>, project: &str) -> Value {
        let state = client.state().await;
        let projects = state["projects"].as_array().unwrap();
        projects
            .iter()
            .find(|p| p["id"] == project)
            .unwrap()
            .clone()
    }

    bob.ok("PATCH", &path, json!({ "own_name": "Anna’s house" }))
        .await;
    bob.ok("PATCH", &path, json!({ "own_color": "pink" })).await;
    let his = seen(&mut bob, &project).await;
    assert_eq!(his["name"], "Anna’s house");
    assert_eq!(his["shared_name"], "Home");
    assert_eq!(his["color"], "pink");
    let hers = seen(&mut anna, &project).await;
    assert_eq!(hers["name"], "Home");
    assert_eq!(hers["shared_name"], NONE);
    bob.err("PATCH", &path, json!({ "own_name": " " }), 400)
        .await;
    bob.err("PATCH", &path, json!({ "own_color": "url(x)" }), 400)
        .await;

    // For everyone, only once the owner allows it.
    let look = json!({ "look": { "tint": "teal" } });
    bob.err("PATCH", &path, json!({ "name": "House" }), 403)
        .await;
    bob.err("PATCH", &path, json!({ "members_edit": true }), 403)
        .await;
    anna.ok("PATCH", &path, json!({ "members_edit": true }))
        .await;
    bob.ok("PATCH", &path, json!({ "name": "House", "color": "red" }))
        .await;
    bob.ok("PUT", &format!("{path}/look"), look.clone()).await;
    bob.err("PATCH", &path, json!({ "archived": true }), 403)
        .await;
    bob.err("PATCH", &path, json!({ "members_edit": false }), 403)
        .await;
    bob.err("DELETE", &path, NONE, 403).await;
    let hers = seen(&mut anna, &project).await;
    assert_eq!(hers["name"], "House");
    assert_eq!(hers["color"], "red");
    let his = seen(&mut bob, &project).await;
    assert_eq!(his["name"], "Anna’s house");
    assert_eq!(his["shared_name"], "House");

    bob.ok(
        "PATCH",
        &path,
        json!({ "own_name": null, "own_color": null }),
    )
    .await;
    let his = seen(&mut bob, &project).await;
    assert_eq!(his["name"], "House");
    assert_eq!(his["shared_name"], NONE);
    anna.ok("PATCH", &path, json!({ "members_edit": false }))
        .await;
    bob.err("PUT", &format!("{path}/look"), look, 403).await;

    let state = bob.state().await;
    let inbox = state["projects"].as_array().unwrap();
    let inbox = id(inbox.iter().find(|p| p["is_inbox"] == true).unwrap());
    bob.err(
        "PATCH",
        &format!("/projects/{inbox}"),
        json!({ "own_name": "Mine" }),
        400,
    )
    .await;
}

#[tokio::test]
async fn members_can_have_their_own_look_for_a_project() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let path = format!("/projects/{project}");
    let (shared, own) = (format!("{path}/look"), format!("{path}/own-look"));
    let invite = anna.ok("POST", &format!("{path}/invites"), NONE).await;
    let invite = token(&invite);
    let mut bob = server.register("bob", Some(&invite)).await;
    bob.call("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;
    async fn seen(client: &mut Client<'_>, project: &str) -> Value {
        let state = client.state().await;
        let projects = state["projects"].as_array().unwrap().clone();
        let mut projects = projects.into_iter();
        projects.find(|p| p["id"] == project).unwrap()
    }
    let tinted = |tint: &str| json!({ "look": { "tint": tint } });
    anna.ok("PUT", &shared, tinted("teal")).await;

    // Only for him, without having to be allowed anything.
    bob.ok("PUT", &own, tinted("pink")).await;
    let his = seen(&mut bob, &project).await;
    assert_eq!(his["look"]["tint"], "pink");
    assert_eq!(his["own_look"], true);
    assert_eq!(his["shared_look"]["tint"], "teal");
    let hers = seen(&mut anna, &project).await;
    assert_eq!(hers["look"]["tint"], "teal");
    assert_eq!(hers["own_look"], NONE);
    // Also when it changes for everyone, or to have none at all.
    anna.ok("PUT", &shared, tinted("blue")).await;
    assert_eq!(look(&mut bob, &project).await["tint"], "pink");
    bob.ok("PUT", &own, json!({ "look": null })).await;
    let his = seen(&mut bob, &project).await;
    assert_eq!(his["look"], NONE);
    assert_eq!(his["own_look"], true);
    assert_eq!(his["shared_look"]["tint"], "blue");
    bob.ok("DELETE", &own, NONE).await;
    let his = seen(&mut bob, &project).await;
    assert_eq!(his["look"]["tint"], "blue");
    assert_eq!(his["own_look"], NONE);

    // A picture of his own is for nobody else.
    let image = new_id();
    let with = |image: &str| json!({ "header": "image", "image": image, "position": 20 });
    bob.err("PUT", &own, json!({ "look": with(&image) }), 400)
        .await;
    let body = json!({ "look": with(&image), "data": picture() });
    bob.ok("PUT", &own, body.clone()).await;
    let used = look(&mut bob, &project).await["image"].clone();
    assert_eq!(used, image);
    bob.ok("GET", &format!("{path}/images/{image}"), NONE).await;
    anna.err("GET", &format!("{path}/images/{image}"), NONE, 404)
        .await;
    anna.err("PUT", &shared, json!({ "look": with(&image) }), 400)
        .await;
    // Nor does it go away with one for everyone.
    let hers = new_id();
    let body_of_hers = json!({ "look": with(&hers), "data": picture() });
    anna.ok("PUT", &shared, body_of_hers).await;
    bob.ok("GET", &format!("{path}/images/{image}"), NONE).await;

    // With the picture of everyone he gets a copy, as they can replace theirs.
    bob.ok("PUT", &own, json!({ "look": with(&hers) })).await;
    let copy = look(&mut bob, &project).await["image"].clone();
    assert_ne!(copy, hers);
    anna.ok("PUT", &shared, tinted("red")).await;
    let copy = format!("{path}/images/{}", copy.as_str().unwrap());
    bob.ok("GET", &copy, NONE).await;

    // Who changes it for everyone sees that too, and can use their own picture.
    anna.ok("PATCH", &path, json!({ "members_edit": true }))
        .await;
    bob.ok("PUT", &own, body).await;
    bob.ok("PUT", &shared, json!({ "look": with(&image) }))
        .await;
    assert_eq!(seen(&mut bob, &project).await["own_look"], NONE);
    anna.ok("GET", &format!("{path}/images/{image}"), NONE)
        .await;

    // It is gone after leaving.
    bob.ok("PUT", &own, tinted("pink")).await;
    let state = bob.state().await;
    let member = state["user"]["id"].as_str().unwrap().to_owned();
    bob.ok("DELETE", &format!("{path}/members/{member}"), NONE)
        .await;
    bob.err("PUT", &own, tinted("pink"), 404).await;
    let inbox = state["projects"].as_array().unwrap();
    let inbox = id(inbox.iter().find(|p| p["is_inbox"] == true).unwrap());
    bob.err(
        "PUT",
        &format!("/projects/{inbox}/own-look"),
        tinted("pink"),
        400,
    )
    .await;
}
