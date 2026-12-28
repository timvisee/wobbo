//! API tests. They use in-memory SQLite, or PostgreSQL when TEST_DATABASE_URL
//! is set. Each test gets its own database or schema.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use wobbo::{App, config::Config};
use tower::ServiceExt;

struct Server(Router);

/// A browser with a session.
struct Client<'a> {
    server: &'a Server,
    cookie: String,
}

async fn server_with(change: impl FnOnce(&mut Config)) -> Server {
    let database_url = match std::env::var("TEST_DATABASE_URL") {
        Err(_) => "sqlite::memory:".to_owned(),
        Ok(url) => {
            sqlx::any::install_default_drivers();
            let schema = format!("test_{}", uuid::Uuid::new_v4().simple());
            let db = sqlx::AnyPool::connect(&url).await.unwrap();
            sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
                .execute(&db)
                .await
                .unwrap();
            format!("{url}?options=-csearch_path%3D{schema}")
        }
    };
    let mut config = Config {
        listen: String::new(),
        database_url,
        public_url: "http://localhost".into(),
        open_signup: false,
        password_login: true,
        oidc: None,
    };
    change(&mut config);
    Server(App::new(config).await.unwrap().router())
}

async fn server() -> Server {
    server_with(|_| {}).await
}

impl Server {
    fn client(&self) -> Client<'_> {
        Client {
            server: self,
            cookie: String::new(),
        }
    }

    /// Register an account, `name@example.com`.
    async fn register(&self, name: &str, invite: Option<&str>) -> Client<'_> {
        let mut client = self.client();
        client
            .ok("POST", "/auth/register", registration(name, invite))
            .await;
        client
    }
}

fn registration(name: &str, invite: Option<&str>) -> Value {
    json!({ "email": format!("{name}@example.com"), "name": name, "password": "correct horse", "invite": invite })
}

impl Client<'_> {
    async fn call(&mut self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api{path}"))
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(if body.is_null() {
                String::new()
            } else {
                body.to_string()
            }))
            .unwrap();
        let response = self.server.0.clone().oneshot(request).await.unwrap();
        if let Some(cookie) = response.headers().get(header::SET_COOKIE) {
            let cookie = cookie.to_str().unwrap();
            assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
            self.cookie = cookie.split(';').next().unwrap().to_owned();
        }
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[track_caller]
    fn ok(&mut self, method: &str, path: &str, body: Value) -> impl Future<Output = Value> {
        let at = std::panic::Location::caller();
        async move {
            let (status, value) = self.call(method, path, body).await;
            assert!(status.is_success(), "{at}: {status} {value}");
            value
        }
    }

    #[track_caller]
    fn err(
        &mut self,
        method: &str,
        path: &str,
        body: Value,
        expected: u16,
    ) -> impl Future<Output = ()> {
        let at = std::panic::Location::caller();
        async move {
            let (status, value) = self.call(method, path, body).await;
            assert_eq!(status.as_u16(), expected, "{at}: {value}");
        }
    }

    async fn state(&mut self) -> Value {
        self.ok("GET", "/state", Value::Null).await
    }

    async fn task(&mut self, body: Value) -> String {
        id(&self.ok("POST", "/tasks", body).await)
    }

    async fn project(&mut self, name: &str) -> String {
        id(&self
            .ok(
                "POST",
                "/projects",
                json!({ "name": name, "color": "teal", "layout": "board" }),
            )
            .await)
    }

    async fn find(&mut self, task: &str) -> Option<Value> {
        let state = self.state().await;
        let tasks = state["tasks"].as_array().unwrap();
        tasks.iter().find(|t| t["id"] == task).cloned()
    }
}

fn id(value: &Value) -> String {
    value["id"].as_str().unwrap().to_owned()
}

fn token(value: &Value) -> String {
    value["token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn first_user_is_admin_and_others_need_an_invite() {
    let server = server().await;
    let mut anyone = server.client();
    assert_eq!(
        anyone.ok("GET", "/auth", Value::Null).await["needs_setup"],
        true
    );
    anyone.err("GET", "/state", Value::Null, 401).await;

    let mut admin = server.register("anna", None).await;
    let state = admin.state().await;
    assert_eq!(state["user"]["is_admin"], true);
    assert_eq!(state["projects"][0]["is_inbox"], true);
    assert_eq!(
        anyone.ok("GET", "/auth", Value::Null).await["needs_setup"],
        false
    );

    anyone
        .err("POST", "/auth/register", registration("bob", None), 403)
        .await;
    anyone
        .err(
            "POST",
            "/auth/register",
            registration("bob", Some("bogus")),
            404,
        )
        .await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    assert_eq!(bob.state().await["user"]["is_admin"], false);
    // Links work once.
    anyone
        .err(
            "POST",
            "/auth/register",
            registration("carl", Some(&invite)),
            404,
        )
        .await;
    bob.err("POST", "/invites", Value::Null, 403).await;
    bob.err("GET", "/admin", Value::Null, 403).await;
}

#[tokio::test]
async fn open_signup_and_disabled_passwords() {
    let server = server_with(|config| config.open_signup = true).await;
    server.register("anna", None).await;
    let mut bob = server.register("bob", None).await;
    assert_eq!(bob.state().await["user"]["is_admin"], false);
    bob.err("POST", "/auth/register", registration("bob", None), 409)
        .await;

    let server = server_with(|config| config.password_login = false).await;
    server
        .client()
        .err("POST", "/auth/register", registration("anna", None), 403)
        .await;
}

#[tokio::test]
async fn sessions_and_passwords() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let mut other = server.client();
    let login = |password: &str| json!({ "email": "Anna@Example.com ", "password": password });
    other.err("POST", "/auth/login", login("wrong"), 401).await;
    other
        .ok("POST", "/auth/login", login("correct horse"))
        .await;
    other.state().await;

    let change = json!({ "current": "wrong", "password": "battery staple" });
    anna.err("POST", "/me/password", change, 400).await;
    let change = json!({ "current": "correct horse", "password": "short" });
    anna.err("POST", "/me/password", change, 400).await;
    let change = json!({ "current": "correct horse", "password": "battery staple" });
    anna.ok("POST", "/me/password", change).await;
    anna.state().await;
    other.err("GET", "/state", Value::Null, 401).await;

    let session = anna.cookie.clone();
    anna.ok("POST", "/auth/logout", Value::Null).await;
    anna.cookie = session;
    anna.err("GET", "/state", Value::Null, 401).await;

    for _ in 0..10 {
        other.err("POST", "/auth/login", login("guess"), 401).await;
    }
    other
        .err("POST", "/auth/login", login("battery staple"), 429)
        .await;
}

#[tokio::test]
async fn admin_manages_users() {
    let server = server().await;
    let mut admin = server.register("anna", None).await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let admin_id = id(&admin.state().await["user"]);
    let bob_id = id(&bob.state().await["user"]);

    admin
        .err(
            "PATCH",
            &format!("/admin/users/{admin_id}"),
            json!({ "disabled": true }),
            400,
        )
        .await;

    let reset = token(
        &admin
            .ok("POST", &format!("/admin/users/{bob_id}/reset"), Value::Null)
            .await,
    );
    let mut visitor = server.client();
    let body = json!({ "token": reset, "password": "a new password" });
    visitor.ok("POST", "/auth/reset", body.clone()).await;
    visitor.state().await;
    bob.err("GET", "/state", Value::Null, 401).await;
    visitor.err("POST", "/auth/reset", body, 400).await;

    admin
        .ok(
            "PATCH",
            &format!("/admin/users/{bob_id}"),
            json!({ "disabled": true }),
        )
        .await;
    visitor.err("GET", "/state", Value::Null, 401).await;
    let login = json!({ "email": "bob@example.com", "password": "a new password" });
    visitor.err("POST", "/auth/login", login.clone(), 401).await;
    admin
        .ok(
            "PATCH",
            &format!("/admin/users/{bob_id}"),
            json!({ "disabled": false }),
        )
        .await;
    visitor.ok("POST", "/auth/login", login).await;
}

#[tokio::test]
async fn task_fields() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = anna
        .task(json!({
            "content": " Water plants ", "priority": 1, "due_date": "2026-01-05", "due_time": "17:00",
            "recurrence": "FREQ=WEEKLY", "labels": ["@home", "slow day", "home"],
        }))
        .await;
    let path = format!("/tasks/{task}");
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["content"], "Water plants");
    assert_eq!(found["labels"], json!(["home", "slow-day"]));
    assert_eq!(found["priority"], 1);

    // Omitted fields are kept, null clears.
    anna.ok("PATCH", &path, json!({ "description": "All of them" }))
        .await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(
        (&found["due_time"], &found["description"]),
        (&json!("17:00"), &json!("All of them"))
    );
    anna.ok("PATCH", &path, json!({ "due_date": null })).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(
        (&found["due_time"], &found["recurrence"]),
        (&Value::Null, &Value::Null)
    );

    for bad in [
        json!({ "content": "  " }),
        json!({ "priority": 5 }),
        json!({ "due_date": "2026-02-30" }),
        json!({ "due_date": "2026-2-3" }),
        json!({ "due_date": "2026-01-05", "due_time": "25:00" }),
        json!({ "due_date": "2026-01-05", "recurrence": "FREQ=NEVER" }),
        json!({ "section_id": "nope" }),
    ] {
        anna.err("PATCH", &path, bad, 400).await;
    }
    anna.ok("DELETE", &path, Value::Null).await;
    assert!(anna.find(&task).await.is_none());
}

#[tokio::test]
async fn completing_and_reopening() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let today = json!({ "today": "2026-01-05" });
    let parent = anna.task(json!({ "content": "Parent" })).await;
    let first = anna
        .task(json!({ "content": "First", "parent_id": parent }))
        .await;
    let second = anna
        .task(json!({ "content": "Second", "parent_id": parent }))
        .await;
    anna.err(
        "POST",
        "/tasks",
        json!({ "content": "Too deep", "parent_id": first }),
        400,
    )
    .await;

    // Completed subtasks stay visible under their open parent.
    anna.ok("POST", &format!("/tasks/{first}/complete"), today.clone())
        .await;
    assert!(anna.find(&first).await.unwrap()["completed_at"].is_i64());
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    anna.ok("POST", &format!("/tasks/{parent}/complete"), today.clone())
        .await;
    assert!(anna.state().await["tasks"].as_array().unwrap().is_empty());
    let completed = anna.ok("GET", "/tasks/completed", Value::Null).await;
    assert_eq!(completed.as_array().unwrap().len(), 3);

    // Undo only reopens what was completed along with the parent.
    anna.ok("POST", &format!("/tasks/{parent}/reopen"), Value::Null)
        .await;
    assert!(anna.find(&first).await.unwrap()["completed_at"].is_i64());
    assert!(anna.find(&second).await.unwrap()["completed_at"].is_null());

    // Recurring tasks move on, with a fresh set of subtasks.
    let rule = json!({ "due_date": "2026-01-01", "recurrence": "FREQ=DAILY" });
    anna.ok("PATCH", &format!("/tasks/{parent}"), rule).await;
    anna.ok("POST", &format!("/tasks/{parent}/complete"), today)
        .await;
    let found = anna.find(&parent).await.unwrap();
    assert_eq!(
        (&found["due_date"], &found["completed_at"]),
        (&json!("2026-01-06"), &Value::Null)
    );
    assert!(anna.find(&first).await.unwrap()["completed_at"].is_null());
}

#[tokio::test]
async fn sections_and_moving() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let section = id(&anna
        .ok(
            "POST",
            &format!("/projects/{project}/sections"),
            json!({ "name": "Doing" }),
        )
        .await);
    let task = anna.task(json!({ "content": "Paint" })).await;
    let child = anna
        .task(json!({ "content": "Buy paint", "parent_id": task }))
        .await;
    let other = anna
        .task(json!({ "content": "Clean", "project_id": project, "section_id": section }))
        .await;

    let order = json!({ "ids": [task, "gone", other],
        "target": { "task_id": task, "project_id": project, "section_id": section } });
    anna.ok("POST", "/tasks/reorder", order).await;
    let found = anna.find(&task).await.unwrap();
    assert_eq!(found["section_id"], json!(section));
    assert_eq!(
        anna.find(&child).await.unwrap()["project_id"],
        json!(project)
    );
    assert!(found["position"].as_i64() < anna.find(&other).await.unwrap()["position"].as_i64());

    // Moving a subtask out of its project detaches it.
    let inbox = id(&anna.state().await["projects"][0]);
    anna.ok(
        "PATCH",
        &format!("/tasks/{child}"),
        json!({ "project_id": inbox }),
    )
    .await;
    assert_eq!(anna.find(&child).await.unwrap()["parent_id"], Value::Null);

    anna.ok("DELETE", &format!("/sections/{section}"), Value::Null)
        .await;
    assert!(anna.find(&task).await.is_none());
    anna.err("DELETE", &format!("/projects/{inbox}"), Value::Null, 400)
        .await;
    anna.ok("DELETE", &format!("/projects/{project}"), Value::Null)
        .await;
    assert_eq!(anna.state().await["projects"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn sharing() {
    let server = server_with(|config| config.open_signup = true).await;
    let mut anna = server.register("anna", None).await;
    let mut bob = server.register("bob", None).await;
    let mut eve = server.register("eve", None).await;
    let bob_id = id(&bob.state().await["user"]);
    let project = anna.project("House").await;
    let path = format!("/projects/{project}");
    let task = anna
        .task(json!({ "content": "Paint", "project_id": project }))
        .await;
    let task_path = format!("/tasks/{task}");

    // Outsiders can't see, touch or be assigned anything.
    bob.err("PATCH", &task_path, json!({ "content": "x" }), 404)
        .await;
    bob.err(
        "POST",
        "/tasks",
        json!({ "content": "x", "project_id": project }),
        404,
    )
    .await;
    bob.err("GET", &format!("{task_path}/comments"), Value::Null, 404)
        .await;
    bob.err(
        "POST",
        &format!("{task_path}/complete"),
        json!({ "today": "2026-01-01" }),
        404,
    )
    .await;
    bob.err("POST", "/tasks/reorder", json!({ "ids": [task] }), 404)
        .await;
    bob.err(
        "POST",
        &format!("{path}/sections"),
        json!({ "name": "x" }),
        404,
    )
    .await;
    bob.err("PATCH", &path, json!({ "favorite": true }), 404)
        .await;
    bob.err("DELETE", &path, Value::Null, 404).await;
    bob.err(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "bob@example.com" }),
        404,
    )
    .await;
    anna.err("PATCH", &task_path, json!({ "assignee_id": bob_id }), 400)
        .await;

    anna.err(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "no@example.com" }),
        400,
    )
    .await;
    anna.ok(
        "POST",
        &format!("{path}/members"),
        json!({ "email": "bob@example.com" }),
    )
    .await;
    anna.ok("PATCH", &task_path, json!({ "assignee_id": bob_id }))
        .await;
    assert_eq!(bob.find(&task).await.unwrap()["assignee_id"], json!(bob_id));
    assert_eq!(
        bob.state().await["members"][&project]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Members work on tasks, but the project itself is up to its owner.
    let comment = id(&bob
        .ok(
            "POST",
            &format!("{task_path}/comments"),
            json!({ "content": "On it" }),
        )
        .await);
    assert_eq!(anna.find(&task).await.unwrap()["comment_count"], 1);
    anna.err("DELETE", &format!("/comments/{comment}"), Value::Null, 404)
        .await;
    bob.err("PATCH", &path, json!({ "name": "Mine" }), 403)
        .await;
    bob.err("DELETE", &path, Value::Null, 403).await;
    bob.err("POST", &format!("{path}/invites"), Value::Null, 403)
        .await;
    bob.ok(
        "PATCH",
        &path,
        json!({ "favorite": true, "layout": "board" }),
    )
    .await;
    let projects = anna.state().await["projects"].clone();
    assert_eq!(projects[1]["favorite"], false);

    // Moving a task to a private project drops the assignee.
    let private = anna.project("Private").await;
    let moved = anna
        .ok("PATCH", &task_path, json!({ "project_id": private }))
        .await;
    assert_eq!(moved["assignee_id"], Value::Null);
    assert!(bob.find(&task).await.is_none());
    anna.ok(
        "PATCH",
        &task_path,
        json!({ "project_id": project, "assignee_id": bob_id }),
    )
    .await;

    // Invite links let others join, once.
    let invite = token(
        &anna
            .ok("POST", &format!("{path}/invites"), Value::Null)
            .await,
    );
    assert_eq!(
        eve.ok("GET", &format!("/invites/{invite}"), Value::Null)
            .await["project"],
        "House"
    );
    eve.ok("POST", &format!("/invites/{invite}/accept"), Value::Null)
        .await;
    assert!(eve.find(&task).await.is_some());
    eve.err(
        "POST",
        &format!("/invites/{invite}/accept"),
        Value::Null,
        404,
    )
    .await;

    // Leaving unassigns.
    bob.ok("DELETE", &format!("{path}/members/{bob_id}"), Value::Null)
        .await;
    assert!(bob.find(&task).await.is_none());
    assert_eq!(anna.find(&task).await.unwrap()["assignee_id"], Value::Null);
}

#[tokio::test]
async fn project_links_by_members_do_not_grant_accounts() {
    let server = server().await;
    let mut admin = server.register("anna", None).await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;

    let project = bob.project("Bobs").await;
    let link = token(
        &bob.ok("POST", &format!("/projects/{project}/invites"), Value::Null)
            .await,
    );
    server
        .client()
        .err(
            "POST",
            "/auth/register",
            registration("carl", Some(&link)),
            403,
        )
        .await;

    // One by an admin does, and adds the new user to the project.
    let project = admin.project("Annas").await;
    let link = token(
        &admin
            .ok("POST", &format!("/projects/{project}/invites"), Value::Null)
            .await,
    );
    let mut carl = server.register("carl", Some(&link)).await;
    assert_eq!(carl.state().await["projects"][1]["name"], "Annas");
}

#[tokio::test]
async fn refuses_cross_site_requests() {
    let server = server().await;
    let request = Request::post("/api/auth/logout")
        .header("sec-fetch-site", "cross-site")
        .body(Body::empty())
        .unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

/// Clients send changes again when they don't know whether they arrived.
#[tokio::test]
async fn changes_can_be_sent_twice() {
    let server = server_with(|config| config.open_signup = true).await;
    let mut anna = server.register("anna", None).await;
    let mut bob = server.register("bob", None).await;
    let new = || uuid::Uuid::now_v7().to_string();
    let (project, section, task, comment) = (new(), new(), new(), new());
    let at = 1_750_000_000_000_i64.max(chrono::Utc::now().timestamp_millis() - 86_400_000);

    for _ in 0..2 {
        let body = json!({ "id": project, "name": "House", "color": "teal", "layout": "list" });
        anna.ok("POST", "/projects", body).await;
        let path = format!("/projects/{project}/sections");
        anna.ok("POST", &path, json!({ "id": section, "name": "Doing" }))
            .await;
        let body = json!({ "id": task, "at": at, "content": "Paint", "project_id": project, "section_id": section });
        anna.ok("POST", "/tasks", body).await;
        let path = format!("/tasks/{task}/comments");
        anna.ok(
            "POST",
            &path,
            json!({ "id": comment, "at": at, "content": "Blue" }),
        )
        .await;
    }
    let state = anna.state().await;
    assert_eq!(state["projects"].as_array().unwrap().len(), 2);
    assert_eq!(state["sections"].as_array().unwrap().len(), 1);
    assert_eq!(state["tasks"].as_array().unwrap().len(), 1);
    assert_eq!(state["tasks"][0]["comment_count"], 1);
    assert_eq!(state["tasks"][0]["created_at"], at);

    // Taken IDs reveal nothing to others.
    bob.err("POST", "/tasks", json!({ "id": task, "content": "x" }), 404)
        .await;
    let body = json!({ "id": project, "name": "x", "color": "teal", "layout": "list" });
    bob.err("POST", "/projects", body, 404).await;
    bob.err("POST", "/tasks", json!({ "id": "x", "content": "x" }), 400)
        .await;

    // Completing an occurrence twice doesn't skip the next one.
    let rule = json!({ "due_date": "2026-01-05", "recurrence": "FREQ=DAILY" });
    anna.ok("PATCH", &format!("/tasks/{task}"), rule).await;
    for _ in 0..2 {
        let body = json!({ "today": "2026-01-05", "due_date": "2026-01-05" });
        anna.ok("POST", &format!("/tasks/{task}/complete"), body)
            .await;
    }
    assert_eq!(anna.find(&task).await.unwrap()["due_date"], "2026-01-06");
}

#[tokio::test]
async fn late_changes_do_not_surprise() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("House").await;
    let moved = anna.task(json!({ "content": "Moved" })).await;
    let other = anna
        .task(json!({ "content": "Other", "project_id": project }))
        .await;

    // Only the dragged task moves, not what has left the list since.
    let target = json!({ "task_id": moved, "project_id": project, "section_id": null });
    let elsewhere = anna.task(json!({ "content": "Elsewhere" })).await;
    let order = json!({ "ids": [elsewhere, moved, other], "target": target });
    anna.ok("POST", "/tasks/reorder", order).await;
    assert_eq!(
        anna.find(&moved).await.unwrap()["project_id"],
        json!(project)
    );
    assert_ne!(
        anna.find(&elsewhere).await.unwrap()["project_id"],
        json!(project)
    );

    // A new subtask brings back a parent that was completed in the meantime.
    let today = json!({ "today": "2026-01-05" });
    anna.ok("POST", &format!("/tasks/{moved}/complete"), today)
        .await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": moved }))
        .await;
    assert!(anna.find(&child).await.is_some() && anna.find(&moved).await.is_some());
}
