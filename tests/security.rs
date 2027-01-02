//! Attempts to get at what belongs to others, or to keep the server busy.

mod common;

use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{Request, StatusCode, header},
};
use common::{Client, Server, id, registration, server, server_with, token};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use wobbo::config::{OidcConfig, Security, SmtpConfig};

/// A request with headers of choice, from some address.
async fn request(
    server: &Server,
    from: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Value,
) -> (StatusCode, String) {
    let mut request = Request::builder().method(method).uri(format!("/api{path}"));
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut content = String::new();
    if !body.is_null() {
        request = request.header(header::CONTENT_TYPE, "application/json");
        content = body.to_string();
    }
    let mut request = request.body(Body::from(content)).unwrap();
    let from: SocketAddr = from.parse().unwrap();
    request.extensions_mut().insert(ConnectInfo(from));
    let response = server.0.clone().oneshot(request).await.unwrap();
    // Errors of single sign-on aren't in the address, or anyone could make them up.
    let to = response.headers().get(header::SET_COOKIE);
    let to = to.map_or("", |to| to.to_str().unwrap()).to_owned();
    assert!(!to.starts_with("sso_error") || response.headers()[header::LOCATION] == "/?sso_error");
    (response.status(), to)
}

#[tokio::test]
async fn other_sites_can_not_make_changes() {
    let server = server_with(|config| config.public_url = "http://todo.lan".into()).await;
    let anna = server.register("anna", None).await;
    let post = async |headers: &[(&str, &str)]| {
        let mut all = vec![("cookie", anna.cookie.as_str())];
        all.extend(headers);
        // Has no body, so browsers send it without asking first.
        request(
            &server,
            "10.0.0.1:1",
            "POST",
            "/me/calendar",
            &all,
            Value::Null,
        )
        .await
        .0
        .as_u16()
    };
    // Browsers leave out Sec-Fetch-Site without HTTPS. Cookies are also sent
    // for other ports and names on the same host.
    for origin in [
        "http://todo.lan:9000",
        "http://evil.todo.lan",
        "https://todo.lan.evil.com",
        "null",
    ] {
        let headers = [("host", "todo.lan"), ("origin", origin)];
        assert_eq!(post(&headers).await, 403, "{origin}");
    }
    assert_eq!(
        post(&[("host", "todo.lan"), ("sec-fetch-site", "same-site")]).await,
        403
    );
    for headers in [
        &[("host", "todo.lan"), ("origin", "http://todo.lan")][..],
        // Reached by its address.
        &[
            ("host", "192.168.1.5:8080"),
            ("origin", "http://192.168.1.5:8080"),
        ],
        // Behind a proxy that sends another host along.
        &[("host", "wobbo:8080"), ("origin", "http://todo.lan")],
        &[
            ("host", "a"),
            ("origin", "http://b"),
            ("sec-fetch-site", "same-origin"),
        ],
        // Not a browser.
        &[("host", "todo.lan")],
    ] {
        assert_eq!(post(headers).await, 200, "{headers:?}");
    }
}

#[tokio::test]
async fn one_network_counts_as_one_address() {
    let server = server().await;
    server.register("anna", None).await;
    let guess = async |from: &str| {
        let body = json!({ "email": "anna@example.com", "password": "guess guess" });
        let (status, _) = request(&server, from, "POST", "/auth/login", &[], body).await;
        status.as_u16()
    };
    // Everyone with IPv6 has at least this many addresses to choose from.
    for n in 1..=10 {
        assert_eq!(guess(&format!("[2001:db8:1:2::{n}]:1")).await, 401);
    }
    assert_eq!(guess("[2001:db8:1:2:ffff::1]:1").await, 429);
    assert_eq!(guess("[2001:db8:1:3::1]:1").await, 401);
    assert_eq!(guess("192.0.2.1:1").await, 401);
}

#[tokio::test]
async fn accounts_can_not_be_made_endlessly() {
    let server = server_with(|config| config.open_signup = true).await;
    let register = async |name: String, from: &str, invite: Option<&str>| {
        let body = registration(&name, invite);
        let (status, _) = request(&server, from, "POST", "/auth/register", &[], body).await;
        status.as_u16()
    };
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let mut statuses = vec![];
    for n in 0..25 {
        statuses.push(register(format!("n{n}"), "192.0.2.1:1", None).await);
    }
    assert_eq!(statuses[..20], [200; 20]);
    assert_eq!(statuses[20..], [429; 5]);
    assert_eq!(register("other".into(), "192.0.2.2:1", None).await, 200);
    // Someone decided on these.
    let invite = token(&invite);
    assert_eq!(
        register("ben".into(), "192.0.2.1:1", Some(&invite)).await,
        200
    );
}

#[tokio::test]
async fn single_sign_on_can_not_be_started_endlessly() {
    let server = server_with(|config| {
        config.oidc = Some(OidcConfig {
            // Nothing listens there.
            issuer: "http://127.0.0.1:1".into(),
            client_id: "wobbo".into(),
            client_secret: "secret".into(),
            name: "Provider".into(),
            button: "Continue".into(),
            auto_redirect: false,
            logout_url: None,
            scopes: vec![],
            groups_claim: "groups".into(),
            allowed_groups: vec![],
            admin_groups: vec![],
            auto_register: true,
            link_by_email: false,
        });
    })
    .await;
    let start = async |from: &str| {
        let (_, to) = request(&server, from, "GET", "/auth/sso", &[], Value::Null).await;
        to
    };
    for _ in 0..30 {
        assert!(start("192.0.2.1:1").await.contains("Single+sign-on+failed"));
    }
    assert!(start("192.0.2.1:1").await.contains("try+again"));
    assert!(start("192.0.2.2:1").await.contains("Single+sign-on+failed"));
}

/// Two people who share nothing, with a project of the first.
async fn strangers(server: &Server) -> (Client<'_>, Client<'_>, String) {
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", Value::Null).await;
    let ben = server.register("ben", Some(&token(&invite))).await;
    let project = anna.project("Private").await;
    (anna, ben, project)
}

#[tokio::test]
async fn references_to_things_of_others_say_nothing() {
    let server = server().await;
    let (mut anna, mut ben, project) = strangers(&server).await;
    let section = id(&anna
        .ok(
            "POST",
            &format!("/projects/{project}/sections"),
            json!({ "name": "S" }),
        )
        .await);
    let mut tasks = vec![
        anna.task(json!({ "content": "Top", "project_id": project }))
            .await,
    ];
    for _ in 0..5 {
        let parent = tasks.last().unwrap();
        tasks.push(
            anna.task(json!({ "content": "Below", "parent_id": parent }))
                .await,
        );
    }
    let user = anna.state().await["user"]["id"].clone();
    let own = ben.task(json!({ "content": "Mine" })).await;

    // The answer is the same as for what doesn't exist, whatever is there.
    let nothing = uuid::Uuid::new_v4().to_string();
    for parent in [&nothing, &tasks[0], &tasks[5]] {
        let body = json!({ "content": "X", "parent_id": parent });
        ben.err("POST", "/tasks", body, 404).await;
        let body = json!({ "parent_id": parent });
        ben.err("PATCH", &format!("/tasks/{own}"), body, 404).await;
    }
    for body in [
        json!({ "section_id": section }),
        json!({ "assignee_id": user }),
        json!({ "turns": [user] }),
    ] {
        ben.err("PATCH", &format!("/tasks/{own}"), body, 400).await;
    }
    for other in [&nothing, &tasks[0]] {
        let path = format!("/tasks/{own}");
        let task = ben.ok("PATCH", &path, json!({ "waits_for": other })).await;
        assert_eq!(task["waits_for"], Value::Null);
    }
    let task = &tasks[0];
    let today = json!({ "today": "2027-01-05" });
    let look = json!({ "look": null });
    let name = json!({ "name": "X" });
    for (method, path, body) in [
        ("GET", format!("/tasks/{task}"), Value::Null),
        ("PATCH", format!("/tasks/{task}"), json!({ "priority": 1 })),
        ("DELETE", format!("/tasks/{task}"), Value::Null),
        ("POST", format!("/tasks/{task}/complete"), today),
        ("POST", format!("/tasks/{task}/reopen"), Value::Null),
        ("POST", format!("/tasks/{task}/restore"), Value::Null),
        ("GET", format!("/tasks/{task}/comments"), Value::Null),
        (
            "POST",
            format!("/tasks/{task}/comments"),
            json!({ "content": "X" }),
        ),
        ("POST", "/tasks/reorder".into(), json!({ "ids": [task] })),
        (
            "PATCH",
            format!("/projects/{project}"),
            json!({ "favorite": true }),
        ),
        ("DELETE", format!("/projects/{project}"), Value::Null),
        ("PUT", format!("/projects/{project}/look"), look),
        (
            "POST",
            format!("/projects/{project}/members"),
            json!({ "email": "ben@example.com" }),
        ),
        ("GET", format!("/projects/{project}/invites"), Value::Null),
        ("POST", format!("/projects/{project}/invites"), Value::Null),
        ("GET", format!("/projects/{project}/links"), Value::Null),
        (
            "POST",
            format!("/projects/{project}/links"),
            json!({ "view": true }),
        ),
        (
            "POST",
            format!("/projects/{project}/sections"),
            name.clone(),
        ),
        (
            "POST",
            format!("/projects/{project}/sections/reorder"),
            json!({ "ids": [section] }),
        ),
        ("PATCH", format!("/sections/{section}"), name),
        ("DELETE", format!("/sections/{section}"), Value::Null),
        ("GET", format!("/templates/source/{project}"), Value::Null),
        (
            "POST",
            "/templates/use".into(),
            json!({ "project_id": project, "sections": [], "tasks": [] }),
        ),
        (
            "GET",
            format!("/activity?project_id={project}"),
            Value::Null,
        ),
        (
            "POST",
            "/me/keys".into(),
            json!({ "name": "K", "access": "read", "project_ids": [project] }),
        ),
        (
            "POST",
            "/me/walls".into(),
            json!({ "name": "W", "theme": "auto", "clock": "auto", "project_ids": [project] }),
        ),
        (
            "POST",
            "/me/webhooks".into(),
            json!({ "name": "W", "url": "https://example.com", "events": ["task.added"], "project_ids": [project] }),
        ),
    ] {
        let at = format!("{method} {path}");
        let (status, value) = ben.call(method, &path, body).await;
        assert_eq!(status, 404, "{at}: {value}");
    }
    let activity = ben
        .ok("GET", &format!("/tasks/{task}/activity"), Value::Null)
        .await;
    assert_eq!(activity["items"], json!([]));
    // Nothing happened.
    assert_eq!(anna.find(task).await.unwrap()["priority"], 4);
}

#[tokio::test]
async fn a_single_request_does_not_keep_the_server_busy() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("P").await;
    let ids = vec!["a"; 400_000];
    let sections = format!("/projects/{project}/sections/reorder");
    for path in ["/projects/reorder", &sections] {
        let start = Instant::now();
        anna.err("POST", path, json!({ "ids": ids }), 400).await;
        assert!(start.elapsed() < Duration::from_secs(5));
    }
    let import = |projects: usize, sections: usize, comments: usize| {
        let project = json!({
            "id": uuid::Uuid::new_v4().to_string(), "inbox": false, "name": "P", "color": "teal",
            "layout": "list", "archived": false, "sections": vec!["S"; sections],
            "tasks": [{ "task": { "content": "T" }, "comments": vec![json!({ "content": "C" }); comments] }],
        });
        json!({ "projects": vec![project; projects] })
    };
    anna.err("POST", "/import", import(1, 1, 200_000), 400)
        .await;
    anna.err("POST", "/import", import(1, 200_000, 1), 400)
        .await;
    anna.ok("POST", "/import", import(1, 100, 1000)).await;

    let task = anna.task(json!({ "content": "T" })).await;
    let target = json!({ "task_id": task, "project_id": project, "section_id": null });
    let order = json!({ "ids": vec![task; 40_000], "target": target });
    let start = Instant::now();
    anna.ok("POST", "/tasks/reorder", order).await;
    assert!(start.elapsed() < Duration::from_secs(10));

    let days = vec!["MO"; 20_000].join(",");
    let rule = format!("FREQ=WEEKLY;INTERVAL=5200;BYDAY={days}");
    let long = json!({ "content": "D", "due_date": "2026-01-01", "recurrence": rule });
    anna.err("POST", "/tasks", long, 400).await;

    let due = json!({ "content": "D", "due_date": "2026-01-01", "recurrence": "FREQ=DAILY" });
    let daily = anna.task(due).await;
    for name in ["A", "B", "C"] {
        anna.task(json!({ "content": name, "parent_id": daily }))
            .await;
    }
    let done = json!({ "today": "2026-01-01", "due_date": "2026-01-01" });
    let path = format!("/tasks/{daily}");
    anna.ok("POST", &format!("{path}/complete"), done).await;
    let done = vec![json!({ "id": "a", "completed_at": 1 }); 60_000];
    let start = Instant::now();
    let reopen = format!("{path}/reopen?due_date=2026-01-01");
    anna.ok("POST", &reopen, json!({ "done": done })).await;
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn odd_text_for_a_new_task_is_read_quickly() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let key = json!({ "name": "K", "access": "write" });
    let key = token(&anna.ok("POST", "/me/keys", key).await);
    let bearer = format!("Bearer {key}");
    for part in [
        "every ",
        "every 1 ",
        "1 1 ",
        "mon,",
        "monday and ",
        "  ",
        "1",
        "1:",
        "in 1 ",
        "a#",
        "@a ",
        "+a ",
        "/",
        "p1",
        "jan ",
        "1 jan ",
        "next ",
        "wait until ",
        "\u{1f600}",
        "every mon, ",
        "every other ",
        "at 1",
        "-1",
        "!",
        "until ",
    ] {
        for end in ["", "x", " tomorrow"] {
            let text = part.repeat(1900 / part.chars().count()) + end;
            let start = Instant::now();
            let body = json!({ "content": format!("x{text}") });
            let headers = [("authorization", bearer.as_str())];
            let path = "/v1/tasks";
            let (status, _) = request(&server, "10.0.0.1:1", "POST", path, &headers, body).await;
            assert_eq!(status, 201, "{part:?}");
            assert!(start.elapsed() < Duration::from_secs(3), "{part:?}");
        }
    }
}

#[tokio::test]
async fn the_log_has_changes_to_what_others_can_see() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("P").await;
    let mut wall =
        json!({ "name": "W", "theme": "auto", "clock": "auto", "project_ids": [project] });
    let display = id(&anna.ok("POST", "/me/walls", wall.clone()).await);
    wall["project_ids"] = Value::Null;
    anna.ok("PUT", &format!("/me/walls/{display}"), wall).await;
    let hook = json!({ "name": "W", "url": "https://example.com/secret", "events": ["task.added"], "project_ids": [project], "enabled": false });
    let hook = id(&anna.ok("POST", "/me/webhooks", hook).await);
    let path = format!("/me/webhooks/{hook}");
    anna.ok("PATCH", &path, json!({ "project_ids": null }))
        .await;
    anna.ok("POST", &format!("{path}/secret"), Value::Null)
        .await;
    let log = anna.ok("GET", "/admin/log", Value::Null).await;
    let actions: Vec<_> = log["entries"].as_array().unwrap().iter().collect();
    let actions: Vec<_> = actions
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions[..5],
        [
            "Renewed the secret of a webhook",
            "Changed which projects a webhook is for",
            "Created a webhook to example.com",
            "Changed a wall display",
            "Created a wall display",
        ]
    );
}

#[tokio::test]
async fn one_network_can_not_ask_for_links_endlessly() {
    let server = server_with(|config| {
        config.smtp = Some(SmtpConfig {
            // Nothing listens there.
            host: "127.0.0.1".into(),
            port: 1,
            security: Security::None,
            login: None,
            from: "todo@example.com".parse().unwrap(),
            timeout: Duration::from_secs(1),
        });
    })
    .await;
    let ask = async |n: u32| {
        let body = json!({ "email": format!("n{n}@example.com") });
        let from = format!("[2001:db8:1:2::{n}]:1");
        let (status, _) = request(&server, &from, "POST", "/auth/forgot", &[], body).await;
        status.as_u16()
    };
    for n in 0..20 {
        assert_eq!(ask(n).await, 204);
    }
    assert_eq!(ask(20).await, 429);
}

/// Someone who signed in with the old password is out, and gets to see that.
#[tokio::test]
async fn devices_notice_when_a_password_is_reset() {
    let app = common::app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let anna = server.register("anna", None).await;
    let link = app.password_reset_link("anna@example.com").await.unwrap();
    let request = Request::builder()
        .uri("/api/events")
        .header(header::COOKIE, &anna.cookie)
        .body(Body::empty())
        .unwrap();
    let events = server.0.clone().oneshot(request).await.unwrap();
    let mut events = events.into_body();
    // Something arrives right away, or some browsers don't notice that they are connected.
    let hello = tokio::time::timeout(Duration::from_secs(5), events.frame()).await;
    let hello = hello.unwrap().unwrap().unwrap().into_data().unwrap();
    assert!(hello.starts_with(b":"));
    let token = link.rsplit('/').next().unwrap();
    let body = json!({ "token": token, "password": "a new password" });
    let mut visitor = server.client();
    visitor.ok("POST", "/auth/reset", body).await;
    let event = tokio::time::timeout(Duration::from_secs(5), events.frame()).await;
    let event = event.unwrap().unwrap().unwrap().into_data().unwrap();
    assert!(event.starts_with(b"data"));
}

#[tokio::test]
async fn administrators_choose_the_limits() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    for bad in [
        json!({ "max_wrong": 2 }),
        json!({ "wait_minutes": 0 }),
        json!({ "max_requests": -1 }),
        json!({ "max_requests": 5 }),
    ] {
        anna.err("PATCH", "/admin/options", bad, 400).await;
    }
    let options = json!({ "max_wrong": 3, "wait_minutes": 7, "max_requests": 100 });
    anna.ok("PATCH", "/admin/options", options).await;

    let body = json!({ "email": "anna@example.com", "password": "guess guess" });
    let guess = async |from: &str| {
        let answer = request(&server, from, "POST", "/auth/login", &[], body.clone());
        answer.await.0.as_u16()
    };
    for _ in 0..3 {
        assert_eq!(guess("192.0.2.1:1").await, 401);
    }
    let mut visitor = server.client();
    for _ in 0..3 {
        visitor.err("POST", "/auth/login", body.clone(), 401).await;
    }
    let (status, error) = visitor.call("POST", "/auth/login", body.clone()).await;
    assert_eq!(status, 429);
    assert!(error.to_string().contains("in 7 minutes"), "{error}");
    let log = anna.ok("GET", "/admin/log", Value::Null).await.to_string();
    assert!(log.contains("Has to wait after too many wrong"), "{log}");

    // Whatever it is, and only for that address.
    let look = async |from: &str| {
        let answer = request(&server, from, "GET", "/auth", &[], Value::Null);
        answer.await.0.as_u16()
    };
    for _ in 0..97 {
        assert_eq!(look("192.0.2.1:1").await, 200);
    }
    assert_eq!(look("192.0.2.1:1").await, 429);
    assert_eq!(look("192.0.2.2:1").await, 200);
}

#[tokio::test]
async fn ids_from_the_trash_of_others_can_not_be_taken() {
    let server = server().await;
    let (mut anna, mut ben, project) = strangers(&server).await;
    let id = |n: u32| format!("01890000-0000-7000-8000-00000000000{n}");
    let (top, below, section) = (id(1), id(2), id(3));
    let sections = format!("/projects/{project}/sections");
    let fields = json!({ "id": section, "name": "Secret" });
    anna.ok("POST", &sections, fields).await;
    let fields =
        json!({ "id": top, "content": "Top", "project_id": project, "section_id": section });
    anna.ok("POST", "/tasks", fields).await;
    let fields = json!({ "id": below, "content": "Below", "parent_id": top });
    anna.ok("POST", "/tasks", fields).await;
    let comment = json!({ "content": "Nobody else can know" });
    let comments = format!("/tasks/{below}/comments");
    anna.ok("POST", &comments, comment).await;
    anna.ok("DELETE", &format!("/tasks/{top}"), Value::Null)
        .await;
    let gone = format!("/sections/{section}");
    anna.ok("DELETE", &gone, Value::Null).await;

    // Ben knows the IDs, for example from a guest link.
    let mine = json!({ "id": top, "content": "Mine" });
    ben.err("POST", "/tasks", mine, 409).await;
    let mine = json!({ "id": below, "content": "Mine" });
    ben.ok("POST", "/tasks", mine).await;
    let state = ben.ok("GET", "/state", Value::Null).await;
    let inbox = state["projects"][0]["id"].as_str().unwrap().to_owned();
    let fields = json!({ "id": section, "name": "Mine" });
    ben.ok("POST", &format!("/projects/{inbox}/sections"), fields)
        .await;

    anna.ok("POST", &format!("/tasks/{top}/restore"), Value::Null)
        .await;
    let theirs = ben.ok("GET", &comments, Value::Null).await;
    assert_eq!(theirs, json!([]));
    let state = anna.ok("GET", "/state", Value::Null).await;
    let tasks = state["tasks"].as_array().unwrap();
    let find = |name: &str| tasks.iter().find(|task| task["content"] == name).unwrap();
    assert_eq!(find("Top")["section_id"], Value::Null);
    assert_eq!(find("Below")["parent_id"], json!(top));
    let restored = find("Below")["id"].as_str().unwrap();
    assert_ne!(restored, below);
    let mine = anna
        .ok("GET", &format!("/tasks/{restored}/comments"), Value::Null)
        .await;
    assert_eq!(mine[0]["content"], "Nobody else can know");
}

#[tokio::test]
async fn who_is_removed_can_not_use_the_link_again() {
    let server = server().await;
    let (mut anna, mut ben, project) = strangers(&server).await;
    let path = format!("/projects/{project}/invites");
    let mut invites = vec![];
    for _ in 0..2 {
        let invite = anna.ok("POST", &path, json!({ "max_uses": 5 })).await;
        invites.push(token(&invite));
    }
    let accept = format!("/invites/{}/accept", invites[0]);
    ben.ok("POST", &accept, Value::Null).await;
    let id = ben.ok("GET", "/state", Value::Null).await["user"]["id"].clone();
    let member = format!("/projects/{project}/members/{}", id.as_str().unwrap());
    anna.ok("DELETE", &member, Value::Null).await;
    assert!(!ben.call("POST", &accept, Value::Null).await.0.is_success());
    // The other one still works.
    let left = anna.ok("GET", &path, Value::Null).await;
    assert_eq!(left.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn an_import_can_not_use_up_all_memory() {
    let server = server().await;
    let (mut anna, _, project) = strangers(&server).await;
    let task = json!({ "content": "Same", "project_id": project });
    let task = anna.ok("POST", "/tasks", task).await;
    let name = "x".repeat(300);
    let tasks: Vec<_> = (0..5000)
        .map(|n| {
            json!({ "source": task["id"], "task": { "content": name }, "comments": [],
                    "parent": (n > 0).then(|| n - 1) })
        })
        .collect();
    let import = json!({ "preview": true, "projects": [{
        "id": "01890000-0000-7000-8000-000000000009", "key": format!("wobbo:{project}"),
        "inbox": false, "name": "Home", "color": "blue", "layout": "list", "archived": false,
        "sections": [], "tasks": tasks,
    }] });
    let (status, error) = anna.call("POST", "/import", import).await;
    assert_eq!(status, 400);
    assert!(error.to_string().contains("too much"), "{error}");
    let empty = vec![json!({}); 400_001];
    let many = json!({ "project_id": project, "sections": [], "tasks": empty });
    let (status, error) = anna.call("POST", "/templates/use", many).await;
    assert_eq!(status, 400);
    assert!(error.to_string().contains("too much"), "{error}");
}

/// A provider for single sign-on that lets everyone in as the same person.
struct Provider {
    url: String,
    /// Who signs in, and when they last typed a password there.
    person: std::sync::Arc<std::sync::Mutex<(String, i64)>>,
    nonce: std::sync::Arc<std::sync::Mutex<String>>,
}

async fn provider() -> Provider {
    use axum::{Json, Router, routing::get};
    use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD as BASE64};
    use hmac::{Hmac, KeyInit, Mac};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let person = std::sync::Arc::new(std::sync::Mutex::new(("anna".to_owned(), 0)));
    let nonce = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let about = json!({
        "issuer": url, "authorization_endpoint": format!("{url}/authorize"),
        "token_endpoint": format!("{url}/token"), "jwks_uri": format!("{url}/keys"),
        "userinfo_endpoint": format!("{url}/me"), "response_types_supported": ["code"],
        "subject_types_supported": ["public"], "id_token_signing_alg_values_supported": ["HS256"],
    });
    let token = {
        let (url, person, nonce) = (url.clone(), person.clone(), nonce.clone());
        move || async move {
            let (name, at) = person.lock().unwrap().clone();
            let now = chrono::Utc::now().timestamp();
            let claims = json!({
                "iss": url, "sub": name, "aud": "wobbo", "iat": now, "exp": now + 60,
                "nonce": *nonce.lock().unwrap(), "auth_time": at,
            });
            let text = format!(
                "{}.{}",
                BASE64.encode(r#"{"alg":"HS256"}"#),
                BASE64.encode(claims.to_string())
            );
            let mut mac = Hmac::<sha2::Sha256>::new_from_slice(b"secret").unwrap();
            mac.update(text.as_bytes());
            let signature = BASE64.encode(mac.finalize().into_bytes());
            Json(json!({
                "access_token": "access", "token_type": "Bearer", "id_token": format!("{text}.{signature}"),
            }))
        }
    };
    let me = {
        let person = person.clone();
        move || async move {
            let name = person.lock().unwrap().0.clone();
            Json(json!({ "sub": name, "name": name, "email": format!("{name}@example.com") }))
        }
    };
    let router = Router::new()
        .route(
            "/.well-known/openid-configuration",
            get(move || async move { Json(about) }),
        )
        .route("/keys", get(|| async { Json(json!({ "keys": [] })) }))
        .route("/token", axum::routing::post(token))
        .route("/me", get(me));
    tokio::spawn(async move { axum::serve(listener, router).await });
    Provider { url, person, nonce }
}

#[tokio::test]
async fn a_first_password_needs_signing_in_again() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let provider = provider().await;
    let issuer = provider.url.clone();
    let server = server_with(|config| {
        config.open_signup = true;
        config.oidc = Some(OidcConfig {
            issuer,
            client_id: "wobbo".into(),
            client_secret: "secret".into(),
            name: "Provider".into(),
            button: "Continue".into(),
            auto_redirect: false,
            logout_url: None,
            scopes: vec![],
            groups_claim: "groups".into(),
            allowed_groups: vec![],
            admin_groups: vec![],
            auto_register: true,
            link_by_email: false,
        });
    })
    .await;
    // Goes there and back with the cookies of a browser. Gives the new ones, where it
    // ends up, and where it went.
    let sign_in = async |session: &str, name: &str, at: i64| {
        let (method, path) = match session {
            "" => ("GET", "/api/auth/sso?to=/today"),
            _ => ("POST", "/api/me/sso/confirm"),
        };
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header("cookie", session)
            .header("sec-fetch-site", "same-origin")
            .header("content-type", "application/json")
            .body(Body::empty())
            .unwrap();
        let answer = server.0.clone().oneshot(request).await.unwrap();
        let flow = answer.headers()["set-cookie"].to_str().unwrap();
        let flow = flow.split(';').next().unwrap().to_owned();
        let there = match answer.headers().get("location") {
            Some(there) => there.to_str().unwrap().to_owned(),
            None => {
                let body = axum::body::to_bytes(answer.into_body(), 10_000).await;
                let body: Value = serde_json::from_slice(&body.unwrap()).unwrap();
                body["url"].as_str().unwrap().to_owned()
            }
        };
        let part = |name: &str| {
            let (_, rest) = there.split_once(&format!("{name}=")).unwrap();
            rest.split('&').next().unwrap().to_owned()
        };
        *provider.nonce.lock().unwrap() = part("nonce");
        *provider.person.lock().unwrap() = (name.to_owned(), at);
        let request = Request::builder()
            .uri(format!(
                "/api/auth/sso/callback?code=code&state={}",
                part("state")
            ))
            .header("cookie", format!("{flow}; {session}"))
            .body(Body::empty())
            .unwrap();
        let answer = server.0.clone().oneshot(request).await.unwrap();
        let cookies = answer.headers().get_all("set-cookie").iter();
        let cookie = cookies
            .filter_map(|cookie| cookie.to_str().unwrap().split(';').next())
            .find(|cookie| cookie.starts_with("session="))
            .unwrap_or_default()
            .to_owned();
        let to = answer.headers()["location"].to_str().unwrap().to_owned();
        (cookie, to, there)
    };
    let now = chrono::Utc::now().timestamp();
    // Whoever comes first sets up the server.
    assert_eq!(sign_in("", "admin", now).await.1, "/setup");
    let (session, to, there) = sign_in("", "anna", now).await;
    assert_eq!(to, "/today");
    assert!(!there.contains("prompt="), "{there}");
    let mut anna = server.client();
    anna.cookie = session.clone();
    let password = json!({ "password": "correct horse battery" });
    // Having signed in doesn't count, as that can be long ago.
    anna.err("POST", "/me/password", password.clone(), 403)
        .await;

    // Nor someone else, or a provider that didn't ask anything.
    let (_, to, _) = sign_in(&session, "bob", now).await;
    assert_eq!(to, "/?sso_error");
    let (_, to, _) = sign_in(&session, "anna", now - 3600).await;
    assert_eq!(to, "/?sso_error");
    anna.err("POST", "/me/password", password.clone(), 403)
        .await;

    // Another browser of the same person doesn't either.
    let (elsewhere, _, _) = sign_in("", "anna", now).await;
    let (_, to, there) = sign_in(&elsewhere, "anna", now).await;
    assert_eq!(to, "/settings/account#password");
    assert!(there.contains("prompt=login") && there.contains("max_age=0"));
    anna.err("POST", "/me/password", password.clone(), 403)
        .await;
    anna.cookie = elsewhere;
    anna.ok("POST", "/me/password", password).await;
}
