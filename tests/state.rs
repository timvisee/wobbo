//! Loading everything at once, and only when it changed.

mod common;

use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use common::{Client, server};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn get(
    client: &Client<'_>,
    path: &str,
    name: header::HeaderName,
    value: &str,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let request = Request::builder()
        .uri(path)
        .header(header::COOKIE, &client.cookie)
        .header(name, value)
        .body(Body::empty())
        .unwrap();
    let response = client.server.0.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let body = body.collect().await.unwrap().to_bytes().to_vec();
    (parts.status, parts.headers, body)
}

#[tokio::test]
async fn only_sends_the_state_when_it_changed() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let task = anna
        .task(json!({ "content": "Mow", "project_id": project, "labels": ["b", "a"] }))
        .await;

    let (status, headers, body) = get(&anna, "/api/state", header::IF_NONE_MATCH, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/json");
    let state: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(state["tasks"][0]["labels"], json!(["a", "b"]));
    let tag = headers[header::ETAG].to_str().unwrap().to_owned();

    for _ in 0..3 {
        let (status, headers, body) = get(&anna, "/api/state", header::IF_NONE_MATCH, &tag).await;
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        assert_eq!(headers[header::ETAG].to_str().unwrap(), tag);
        // The app takes it for the answer of a proxy without this.
        assert!(headers.contains_key("x-wobbo") && body.is_empty());
    }

    // Everything that is part of it counts.
    let mut tags = vec![tag];
    for (method, path, body) in [
        (
            "PATCH",
            format!("/tasks/{task}"),
            json!({ "content": "Mow the lawn" }),
        ),
        (
            "POST",
            format!("/tasks/{task}/comments"),
            json!({ "content": "Done soon" }),
        ),
        (
            "PUT",
            "/labels".into(),
            json!({ "name": "a", "color": "red", "favorite": true }),
        ),
        (
            "PATCH",
            "/me".into(),
            json!({ "settings": { "theme": "dark" } }),
        ),
        (
            "POST",
            format!("/projects/{project}/sections"),
            json!({ "name": "Garden" }),
        ),
        (
            "PATCH",
            "/admin/options".into(),
            json!({ "announcement": "Hello" }),
        ),
        ("DELETE", format!("/tasks/{task}"), Value::Null),
    ] {
        anna.ok(method, &path, body).await;
        let last = tags.last().unwrap();
        let (status, headers, _) = get(&anna, "/api/state", header::IF_NONE_MATCH, last).await;
        assert_eq!(status, StatusCode::OK, "{method} {path}");
        tags.push(headers[header::ETAG].to_str().unwrap().to_owned());
    }

    // Someone else has something else.
    let invite = anna.ok("POST", "/invites", json!({})).await;
    let bob = server.register("bob", invite["token"].as_str()).await;
    let last = tags.last().unwrap();
    let (status, ..) = get(&bob, "/api/state", header::IF_NONE_MATCH, last).await;
    assert_eq!(status, StatusCode::OK);
    let nobody = server.client();
    let (status, ..) = get(&nobody, "/api/state", header::IF_NONE_MATCH, last).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn includes_what_is_done_below_open_tasks() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let mut tasks = vec![];
    for name in ["Top", "Middle", "Bottom"] {
        let parent = tasks.last();
        let task = json!({ "content": name, "project_id": project, "parent_id": parent });
        tasks.push(anna.task(task).await);
    }
    let names = |state: Value| -> Vec<String> {
        let tasks = state["tasks"].as_array().unwrap().iter();
        tasks
            .map(|task| task["content"].as_str().unwrap().to_owned())
            .collect()
    };
    let done = json!({ "today": "2027-01-01" });
    // This also completes the one at the bottom.
    let path = format!("/tasks/{}/complete", tasks[1]);
    anna.ok("POST", &path, done.clone()).await;
    let mut found = names(anna.state().await);
    found.sort();
    assert_eq!(found, ["Bottom", "Middle", "Top"]);
    let path = format!("/tasks/{}/complete", tasks[0]);
    anna.ok("POST", &path, done).await;
    assert!(names(anna.state().await).is_empty());
}

#[tokio::test]
async fn sends_compressed_files() {
    let server = server().await;
    let client = server.client();
    let (status, headers, _) = get(&client, "/", header::ACCEPT_ENCODING, "identity").await;
    // The web app isn't always built.
    if status != StatusCode::OK {
        return;
    }
    assert!(!headers.contains_key(header::CONTENT_ENCODING));
    // Pages are compressed for everyone, as what they tell about a link differs.
    // Other files were compressed before.
    for (path, encoding, kind) in [
        ("/", "gzip", "text/html"),
        ("/sw.js", "gzip", "text/javascript"),
        ("/sw.js", "br", "text/javascript"),
    ] {
        let (_, headers, whole) = get(&client, path, header::ACCEPT_ENCODING, "identity").await;
        // It gives a page instead when just those are there.
        if headers[header::CONTENT_TYPE] != kind {
            continue;
        }
        let accept = format!("deflate, {encoding}");
        let (_, headers, body) = get(&client, path, header::ACCEPT_ENCODING, &accept).await;
        assert_eq!(headers[header::CONTENT_ENCODING], encoding, "{path}");
        assert!(body.len() < whole.len());
    }
}
