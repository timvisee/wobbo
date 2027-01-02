//! Demo mode, where anyone can open an account for a while.

mod common;

use common::*;
use serde_json::{Value, json};
use wobbo::{App, config::Demo, db::now};

fn demo() -> Demo {
    Demo {
        hours: 24,
        email_domain: "demo.example".into(),
        per_address: 50,
        max_accounts: 2000,
        email: false,
    }
}

/// A server with an administrator.
async fn start(change: impl FnOnce(&mut Demo)) -> (App, Server) {
    let mut demo = demo();
    change(&mut demo);
    let app = app_with(|config| config.demo = Some(demo)).await;
    let server = Server(app.clone().router());
    (app, server)
}

async fn open<'a>(server: &'a Server, name: &str) -> Client<'a> {
    let mut visitor = server.client();
    let input = json!({ "name": name, "timezone": "Europe/Amsterdam" });
    visitor.ok("POST", "/auth/demo", input).await;
    visitor
}

/// Let the time of an account run out.
async fn end(app: &App, client: &mut Client<'_>) {
    let id = client.state().await["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    sqlx::query("UPDATE users SET demo_until = $1 WHERE id = $2")
        .bind(now() - 1)
        .bind(id)
        .execute(&app.db)
        .await
        .unwrap();
}

async fn count(app: &App, table: &str) -> i64 {
    let sql = format!("SELECT COUNT(*) FROM {table}");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(&app.db)
        .await
        .unwrap()
}

fn project(state: &Value, name: &str) -> String {
    let projects = state["projects"].as_array().unwrap();
    id(projects
        .iter()
        .find(|project| project["name"] == name)
        .unwrap())
}

fn address(state: &Value) -> String {
    state["user"]["email"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn is_off_by_default() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let info = anna.ok("GET", "/auth", Value::Null).await;
    assert_eq!(info["demo"], Value::Null);
    anna.err("POST", "/auth/demo", json!({}), 403).await;
    anna.err("POST", "/me/demo/code", Value::Null, 400).await;
}

#[tokio::test]
async fn opens_with_examples() {
    let (app, server) = start(|_| {}).await;
    // A visitor can never become administrator.
    let mut early = server.client();
    early.err("POST", "/auth/demo", json!({}), 403).await;
    let mut admin = server.register("admin", None).await;

    let info = early.ok("GET", "/auth", Value::Null).await;
    assert_eq!(info["demo"]["hours"], 24);
    assert!(!info["demo"]["name"].as_str().unwrap().is_empty());

    let mut eva = open(&server, " Eva ").await;
    let state = eva.state().await;
    assert_eq!(state["user"]["name"], "Eva");
    assert_eq!(state["user"]["is_admin"], false);
    assert!(address(&state).ends_with("@demo.example"));
    let until = state["user"]["demo_until"].as_i64().unwrap();
    assert!((until - now() - 24 * 3_600_000).abs() < 60_000);
    let tasks = state["tasks"].as_array().unwrap();
    for key in [
        "due_date",
        "due_time",
        "recurrence",
        "parent_id",
        "waits_for",
        "wait_until",
        "assignee_id",
        "section_id",
    ] {
        assert!(
            tasks.iter().any(|task| !task[key].is_null()),
            "no task has {key}"
        );
    }
    assert!(
        tasks
            .iter()
            .any(|task| task["turns"].as_array().unwrap().len() == 2)
    );
    // One links to another.
    let guests = tasks
        .iter()
        .find(|task| task["content"] == "Count the guests");
    let link = format!("/today?task={}", id(guests.unwrap()));
    let links = |task: &Value| task["content"].as_str().unwrap().contains(&link);
    assert!(tasks.iter().any(links));
    let archived = sqlx::query_scalar("SELECT name FROM sections WHERE archived = 1");
    let archived: Vec<String> = archived.fetch_all(&app.db).await.unwrap();
    assert_eq!(archived, ["Invitations"]);
    let stats = eva.ok("GET", "/stats", Value::Null).await;
    assert!(stats.to_string().len() > 200);

    // Everyone has the same Sam, but nothing else of each other.
    let mut finn = open(&server, "").await;
    let other = finn.state().await;
    assert!(!other["user"]["name"].as_str().unwrap().is_empty());
    assert_ne!(address(&other), address(&state));
    let sam = |state: &Value| {
        let members = state["members"][project(state, "Home")].as_array().unwrap();
        id(members
            .iter()
            .find(|member| member["name"] == "Sam")
            .unwrap())
    };
    assert_eq!(sam(&other), sam(&state));
    assert!(!other.to_string().contains("Eva"));
    let trip = state["members"][project(&state, "Trip to Norway")].as_array();
    assert_eq!(trip.unwrap().len(), 3);

    let list = admin.ok("GET", "/admin/users?only=demo", Value::Null).await;
    // With Sam and Alex.
    assert_eq!(list["total"], 4);
    assert!(list["users"][0]["demo_until"].is_i64());
    assert_eq!(count(&app, "users").await, 5);
}

#[tokio::test]
async fn some_examples_are_done() {
    let (app, server) = start(|_| {}).await;
    server.register("admin", None).await;
    open(&server, "Eva").await;
    let sql = "SELECT content FROM tasks WHERE completed_at IS NOT NULL ORDER BY content";
    let done: Vec<String> = sqlx::query_scalar(sql).fetch_all(&app.db).await.unwrap();
    for name in ["Buy stamps", "Lemons", "Open this task"] {
        assert!(done.iter().any(|task| task == name), "{name} in {done:?}");
    }
}

#[tokio::test]
async fn everything_is_gone_in_the_end() {
    let (app, server) = start(|_| {}).await;
    let mut admin = server.register("admin", None).await;
    let before = (count(&app, "projects").await, count(&app, "tasks").await);
    let mut eva = open(&server, "Eva").await;
    let mut finn = open(&server, "Finn").await;
    let token = token(
        &eva.ok(
            "POST",
            "/me/keys",
            json!({ "name": "Key", "access": "read" }),
        )
        .await,
    );
    app.end_demos_for_tests().await;
    eva.state().await;

    // It ends right away, also before it is deleted.
    end(&app, &mut eva).await;
    eva.err("GET", "/state", Value::Null, 401).await;
    let request = axum::http::Request::builder()
        .uri("/api/v1/projects")
        .header("authorization", format!("Bearer {token}"))
        .body(axum::body::Body::empty())
        .unwrap();
    let response = tower::ServiceExt::oneshot(server.0.clone(), request).await;
    assert_eq!(response.unwrap().status(), 401);

    app.end_demos_for_tests().await;
    let users = admin.ok("GET", "/admin/users", Value::Null).await;
    assert!(!users.to_string().contains("Eva"));
    assert!(users.to_string().contains("Sam"));
    finn.state().await;

    // The last one can go by itself, and then Sam does too.
    let state = finn.state().await;
    let confirm = json!({ "email": address(&state) });
    finn.ok("POST", "/me/delete", confirm).await;
    app.end_demos_for_tests().await;
    assert_eq!(count(&app, "users").await, 3);
    // Time is up for Sam and Alex at the same moment as for the last one.
    sqlx::query("UPDATE users SET demo_until = 1 WHERE name IN ('Sam', 'Alex')")
        .execute(&app.db)
        .await
        .unwrap();
    app.end_demos_for_tests().await;
    assert_eq!(count(&app, "users").await, 1);
    let after = (count(&app, "projects").await, count(&app, "tasks").await);
    assert_eq!(after, before);
    // And a new one comes with a new demo.
    let state = open(&server, "Gina").await.state().await;
    assert!(state.to_string().contains("Sam"));
    assert_eq!(state["templates"].as_array().unwrap().len(), 2);

    // A later demo can end earlier, when the hours changed. They stay for the others.
    let far = i64::MAX / 2;
    sqlx::query("UPDATE users SET demo_until = $1 WHERE demo_until IS NOT NULL")
        .bind(far)
        .execute(&app.db)
        .await
        .unwrap();
    open(&server, "Hugo").await;
    let users = admin.ok("GET", "/admin/users", Value::Null).await;
    let users = users["users"].as_array().unwrap();
    let examples: Vec<_> = users
        .iter()
        .filter(|user| user["is_example"] == true)
        .collect();
    assert_eq!(examples.len(), 2);
    assert!(examples.iter().all(|user| user["demo_until"] == far));
}

#[tokio::test]
async fn signs_in_elsewhere_with_a_code() {
    let (_, server) = start(|_| {}).await;
    server.register("admin", None).await;
    let mut eva = open(&server, "Eva").await;
    let email = address(&eva.state().await);
    let made = eva.ok("POST", "/me/demo/code", Value::Null).await;
    let code = made["code"].as_str().unwrap().to_owned();
    assert_eq!(code.len(), 9);

    let mut phone = server.client();
    let wrong = json!({ "email": email, "code": "AAAA-AAAA" });
    phone.err("POST", "/auth/demo/code", wrong, 401).await;
    let other = json!({ "email": "admin@example.com", "code": code });
    phone.err("POST", "/auth/demo/code", other, 401).await;
    let right =
        json!({ "email": email.to_uppercase(), "code": code.to_lowercase().replace('-', " ") });
    phone.ok("POST", "/auth/demo/code", right.clone()).await;
    assert_eq!(address(&phone.state().await), email);
    // Only once.
    let mut tablet = server.client();
    tablet.err("POST", "/auth/demo/code", right, 401).await;

    // A new code replaces the one from before.
    let first = eva.ok("POST", "/me/demo/code", Value::Null).await;
    eva.ok("POST", "/me/demo/code", Value::Null).await;
    let old = json!({ "email": email, "code": first["code"] });
    tablet.err("POST", "/auth/demo/code", old, 401).await;
    for _ in 0..10 {
        let guess = json!({ "email": email, "code": "AAAA-AAAA" });
        tablet.call("POST", "/auth/demo/code", guess).await;
    }
    let guess = json!({ "email": email, "code": "AAAA-AAAA" });
    tablet.err("POST", "/auth/demo/code", guess, 429).await;
}

#[tokio::test]
async fn cannot_bother_others() {
    let (_, server) = start(|_| {}).await;
    let mut admin = server.register("admin", None).await;
    let mut eva = open(&server, "Eva").await;
    let mut finn = open(&server, "Finn").await;
    let (state, other) = (eva.state().await, finn.state().await);
    let trip = project(&state, "Trip to Norway");
    let members = format!("/projects/{trip}/members");

    // Not even whether someone has an account here.
    let (status, known) = eva
        .call("POST", &members, json!({ "email": "admin@example.com" }))
        .await;
    assert_eq!(status, 400);
    let (_, unknown) = eva
        .call("POST", &members, json!({ "email": "nobody@example.com" }))
        .await;
    assert_eq!(known, unknown);
    eva.ok("POST", &members, json!({ "email": address(&other) }))
        .await;
    let shared = finn.state().await;
    let projects = shared["projects"].as_array().unwrap();
    assert!(projects.iter().any(|project| id(project) == trip));

    for (method, path, body) in [
        (
            "POST",
            "/me/email",
            json!({ "email": "eva@example.com", "password": "" }),
        ),
        (
            "POST",
            "/me/password",
            json!({ "password": "correct horse battery" }),
        ),
        ("POST", "/me/two-step", json!({ "password": "" })),
        (
            "PUT",
            "/me/notifications/ntfy",
            json!({ "url": "https://ntfy.sh/topic" }),
        ),
        ("PUT", "/me/notifications/email", Value::Null),
        (
            "PUT",
            "/me/notifications/push",
            json!({ "endpoint": "https://example.com/", "p256dh": "", "auth": "" }),
        ),
    ] {
        let (status, _) = eva.call(method, path, body).await;
        assert!(status.is_client_error(), "{method} {path}: {status}");
    }
    let look = json!({ "look": { "header": "image", "image": trip }, "data": "abcd" });
    eva.err("PUT", &format!("/projects/{trip}/look"), look, 403)
        .await;
    for _ in 0..2 {
        eva.ok(
            "POST",
            "/me/keys",
            json!({ "name": "Key", "access": "read" }),
        )
        .await;
    }
    eva.err(
        "POST",
        "/me/keys",
        json!({ "name": "Key", "access": "read" }),
        400,
    )
    .await;

    // Nobody gets to be Sam.
    let sam = state["members"][&trip].as_array().unwrap();
    let sam = id(sam.iter().find(|member| member["name"] == "Sam").unwrap());
    let path = format!("/admin/users/{sam}");
    let change = json!({ "is_admin": true });
    admin.err("PATCH", &path, change, 400).await;
    let path = format!("{path}/reset");
    admin.err("POST", &path, Value::Null, 400).await;
}

#[tokio::test]
async fn limits_what_an_account_has() {
    let (_, server) = start(|_| {}).await;
    server.register("admin", None).await;
    let mut eva = open(&server, "Eva").await;
    for i in 0..16 {
        eva.project(&format!("Project {i}")).await;
    }
    let one_more = json!({ "name": "More", "color": "teal", "layout": "list" });
    eva.err("POST", "/projects", one_more, 400).await;

    // Also when everything in it is refused.
    let large = json!({ "content": "x", "description": "x".repeat(1_900_000) });
    let mut answers = vec![];
    for _ in 0..12 {
        let (status, _) = eva.call("POST", "/tasks", large.clone()).await;
        answers.push(status.as_u16());
    }
    assert_eq!(answers.last(), Some(&429), "{answers:?}");
    eva.state().await;
}

#[tokio::test]
async fn limits_how_many_there_are() {
    let (_, server) = start(|demo| demo.max_accounts = 2).await;
    server.register("admin", None).await;
    open(&server, "Eva").await;
    open(&server, "Finn").await;
    let mut visitor = server.client();
    visitor.err("POST", "/auth/demo", json!({}), 503).await;

    let (_, server) = start(|demo| demo.per_address = 1).await;
    server.register("admin", None).await;
    open(&server, "Eva").await;
    let mut visitor = server.client();
    visitor.err("POST", "/auth/demo", json!({}), 429).await;
}

#[tokio::test]
async fn can_become_a_normal_account() {
    let (app, server) = start(|_| {}).await;
    let mut admin = server.register("admin", None).await;
    let mut eva = open(&server, "Eva").await;
    let user = eva.state().await["user"].clone();
    let path = format!("/admin/users/{}", id(&user));
    admin
        .err("PATCH", &path, json!({ "is_admin": true }), 400)
        .await;
    admin
        .err("POST", &format!("{path}/reset"), Value::Null, 400)
        .await;
    let keep = format!("{path}/keep");
    eva.err("POST", &keep, json!({ "email": "eva@example.com" }), 403)
        .await;
    admin
        .err("POST", &keep, json!({ "email": "admin@example.com" }), 400)
        .await;
    assert!(eva.state().await["user"]["demo_until"].is_i64());

    let link = admin
        .ok("POST", &keep, json!({ "email": "eva@example.com" }))
        .await;
    let reset = json!({ "token": token(&link), "password": "correct horse battery" });
    let mut browser = server.client();
    browser.ok("POST", "/auth/reset", reset).await;
    let state = browser.state().await;
    assert_eq!(state["user"]["demo_until"], Value::Null);
    assert_eq!(address(&state), "eva@example.com");
    sqlx::query("UPDATE users SET demo_until = 1 WHERE name IN ('Sam', 'Alex')")
        .execute(&app.db)
        .await
        .unwrap();
    app.end_demos_for_tests().await;
    // The examples stay, without Sam and Alex.
    let state = browser.state().await;
    let home = project(&state, "Home");
    assert_eq!(state["members"][&home].as_array().unwrap().len(), 1);
    let email = json!({ "email": "eva@example.org", "password": "correct horse battery" });
    browser.ok("POST", "/me/email", email).await;
}

#[tokio::test]
async fn examples_have_no_limits() {
    let (_, server) = start(|_| {}).await;
    let mut admin = server.register("admin", None).await;
    // Three projects each, so this is more than one account can have.
    for i in 0..9 {
        open(&server, &format!("Visitor {i}")).await;
    }
    let users = admin.ok("GET", "/admin/users", Value::Null).await;
    let users = users["users"].as_array().unwrap();
    let sam = users.iter().find(|user| user["name"] == "Sam").unwrap();
    assert!(sam["projects"].as_i64().unwrap() > 20);
}

#[tokio::test]
async fn cleaning_up_ends_them_too() {
    let (app, server) = start(|_| {}).await;
    let mut admin = server.register("admin", None).await;
    let mut eva = open(&server, "Eva").await;
    end(&app, &mut eva).await;
    admin.ok("POST", "/admin/jobs/clean-up", Value::Null).await;
    for _ in 0..400 {
        // The administrator, Sam and Alex, who have some time left.
        if count(&app, "users").await == 3 {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("it is still there");
}
