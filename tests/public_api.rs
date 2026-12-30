//! Tests of the public API. Every request goes through `Api::call`, which
//! checks it and its response against `docs/openapi.json`. As others rely on
//! this API, think twice before changing what is expected here.

mod common;

use std::{cell::RefCell, collections::BTreeSet};

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use common::{Client, Server, server};
use http_body_util::BodyExt;
use serde_json::{Map, Value, json};
use tower::ServiceExt;

const NONE: Value = Value::Null;

struct Api<'a> {
    server: &'a Server,
    token: String,
    spec: Value,
    /// Operations that succeeded, to find those without a test.
    used: RefCell<BTreeSet<String>>,
}

/// Refuse fields that the spec doesn't mention.
fn make_strict(schema: &mut Value) {
    if let Some(fields) = schema.as_object_mut() {
        if fields.contains_key("properties") {
            fields.insert("additionalProperties".into(), json!(false));
        }
        fields.values_mut().for_each(make_strict);
    }
}

impl<'a> Api<'a> {
    async fn new(client: &mut Client<'a>, key: Value) -> Self {
        let mut spec: Value = serde_json::from_str(include_str!("../docs/openapi.json")).unwrap();
        make_strict(&mut spec["components"]["schemas"]);
        let created = client.ok("POST", "/me/keys", key).await;
        Self {
            server: client.server,
            token: created["token"].as_str().unwrap().to_owned(),
            spec,
            used: Default::default(),
        }
    }

    fn validate(&self, content: &Value, value: &Value) {
        let reference = &content["content"]["application/json"]["schema"]["$ref"];
        let schema = json!({ "$ref": reference, "components": self.spec["components"] });
        let validator = jsonschema::options()
            .should_validate_formats(true)
            .build(&schema)
            .unwrap();
        let errors: Vec<_> = validator
            .iter_errors(value)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{reference}: {errors:?} in {value}");
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token));
        let request = if body.is_null() {
            request.body(Body::empty())
        } else {
            request
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
        };
        let response = self.server.0.clone().oneshot(request.unwrap()).await;
        let response = response.unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&bytes).unwrap_or_default();

        // Find the path in the spec, where IDs are replaced by a parameter.
        let parts: Vec<_> = path.split('?').next().unwrap().split('/').collect();
        let template = match parts[..] {
            ["", "labels", _] => "/labels/{name}".to_owned(),
            ["", kind, _] => format!("/{kind}/{{id}}"),
            ["", kind, _, action] => format!("/{kind}/{{id}}/{action}"),
            _ => parts.join("/"),
        };
        let operation = &self.spec["paths"][&template][method.to_lowercase()];
        assert!(
            operation.is_object(),
            "{method} {template} isn't in the spec"
        );
        let mut expected = &operation["responses"][status.to_string()];
        if let Some(reference) = expected["$ref"].as_str() {
            expected = self.spec.pointer(&reference[1..]).unwrap();
        }
        assert!(
            expected.is_object(),
            "{method} {template} gave {status}: {value}"
        );
        if expected["content"].is_object() {
            self.validate(expected, &value);
        } else {
            assert!(bytes.is_empty());
        }
        if status < 300 {
            if !body.is_null() {
                self.validate(&operation["requestBody"], &body);
            }
            self.used
                .borrow_mut()
                .insert(format!("{method} {template}"));
        }
        (status, value)
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, value) = self.call(method, path, body).await;
        assert!(status < 300, "{method} {path} gave {status}: {value}");
        value
    }

    async fn fails(&self, status: u16, method: &str, path: &str, body: Value) {
        let (actual, value) = self.call(method, path, body).await;
        assert_eq!(actual, status, "{method} {path}: {value}");
    }
}

fn id(value: &Value) -> &str {
    value["id"].as_str().unwrap()
}

#[tokio::test]
async fn everything_in_the_spec() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let api = Api::new(&mut anna, json!({ "name": "All", "access": "write" })).await;
    assert_eq!(api.ok("GET", "/key", NONE).await["access"], "write");

    // Projects and sections.
    let project = api.ok("POST", "/projects", json!({ "name": "Home" })).await;
    let project = id(&project);
    let projects = api.ok("GET", "/projects", NONE).await;
    assert_eq!(projects["items"].as_array().unwrap().len(), 2);
    api.ok("GET", &format!("/projects/{project}"), NONE).await;
    let members = api
        .ok("GET", &format!("/projects/{project}/members"), NONE)
        .await;
    assert_eq!(members["items"][0]["name"], "anna");
    api.fails(
        400,
        "POST",
        "/projects",
        json!({ "name": "x", "color": "beige" }),
    )
    .await;
    let input = json!({ "project_id": project, "name": " Chores " });
    let section = api.ok("POST", "/sections", input).await;
    let listed = api
        .ok("GET", &format!("/sections?project_id={project}"), NONE)
        .await;
    assert_eq!(listed["items"], json!([section]));
    api.fails(400, "GET", "/sections", NONE).await;

    // Tasks.
    let input = json!({
        "id": "01942f4e-0000-7000-8000-000000000001", "content": "Water plants", "description": "All",
        "priority": 2, "project_id": project, "section_id": id(&section), "labels": ["garden"],
        "due_date": "2026-01-05", "due_time": "09:00", "recurrence": "FREQ=DAILY",
        "assignee_id": members["items"][0]["id"],
    });
    let task = api.ok("POST", "/tasks", input.clone()).await;
    for (field, value) in input.as_object().unwrap() {
        assert_eq!(&task[field], value, "{field}");
    }
    api.fails(409, "POST", "/tasks", input).await;
    let path = format!("/tasks/{}", id(&task));
    assert_eq!(api.ok("GET", &path, NONE).await, task);
    let input = json!({ "content": "Child", "parent_id": task["id"] });
    let child = api.ok("POST", "/tasks", input).await;
    assert_eq!(child["project_id"], project);
    let changes = json!({ "content": "Water all", "due_time": null, "assignee_id": null });
    let changed = api.ok("PATCH", &path, changes).await;
    assert_eq!(changed["content"], "Water all");
    assert!(changed["due_time"].is_null() && changed["due_date"] == "2026-01-05");

    // A repeating task moves on, just once.
    for outcome in ["repeated", "unchanged"] {
        let input = json!({ "today": "2026-01-05", "due_date": "2026-01-05" });
        let task = api.ok("POST", &format!("{path}/complete"), input).await;
        assert_eq!(task["due_date"], "2026-01-06");
        assert_eq!(task["outcome"], outcome);
    }
    let child = format!("/tasks/{}", id(&child));
    let done = api.ok("POST", &format!("{child}/complete"), NONE).await;
    assert!(done["completed_at"].is_string());
    let done = api.ok("GET", "/tasks?completed=true", NONE).await;
    assert_eq!(done["items"].as_array().unwrap().len(), 1);
    let open = api.ok("POST", &format!("{child}/reopen"), NONE).await;
    assert!(open["completed_at"].is_null());

    // Back to the occurrence that was completed by mistake.
    let input = json!({ "due_date": "2026-01-05" });
    let back = api.ok("POST", &format!("{path}/reopen"), input).await;
    assert_eq!(back["due_date"], "2026-01-05");
    api.ok(
        "POST",
        &format!("{path}/complete"),
        json!({ "today": "2026-01-05" }),
    )
    .await;
    assert_eq!(api.call("GET", "/activity?projectid=1", NONE).await.0, 400);

    // Comments.
    let comments = format!("{path}/comments");
    let comment = api
        .ok("POST", &comments, json!({ "content": "Hello" }))
        .await;
    let listed = api.ok("GET", &comments, NONE).await;
    assert_eq!(listed["items"], json!([comment]));

    let own = format!("/comments/{}", id(&comment));
    let changed = api.ok("PATCH", &own, json!({ "content": "Bye" })).await;
    assert_eq!(changed["content"], "Bye");
    api.ok("DELETE", &own, NONE).await;
    api.fails(404, "DELETE", &own, NONE).await;

    // Changing the rest.
    let labels = api.ok("GET", "/labels", NONE).await;
    assert_eq!(labels["items"][0]["name"], "garden");
    let changes = json!({ "name": "yard", "color": "green" });
    let label = api.ok("PATCH", "/labels/garden", changes).await;
    assert_eq!(
        label,
        json!({ "name": "yard", "color": "green", "favorite": false })
    );
    let task = api.ok("GET", &path, NONE).await;
    assert_eq!(task["labels"], json!(["yard"]));
    api.ok("DELETE", "/labels/yard", NONE).await;
    api.fails(404, "DELETE", "/labels/yard", NONE).await;
    let extra = api
        .ok("POST", "/projects", json!({ "name": "Extra" }))
        .await;
    let extra_path = format!("/projects/{}", id(&extra));
    let changes = json!({ "name": "More", "archived": true, "favorite": true });
    let changed = api.ok("PATCH", &extra_path, changes).await;
    assert!(changed["name"] == "More" && changed["archived"] == true);
    let input = json!({ "project_id": extra["id"], "name": "Old" });
    let old = api.ok("POST", "/sections", input).await;
    let old = format!("/sections/{}", id(&old));
    let changed = api.ok("PATCH", &old, json!({ "name": "New" })).await;
    assert_eq!(api.ok("GET", &old, NONE).await, changed);
    api.ok("DELETE", &old, NONE).await;
    api.fails(404, "GET", &old, NONE).await;
    api.ok("PATCH", &extra_path, json!({ "archived": false }))
        .await;
    api.fails(409, "DELETE", &extra_path, NONE).await;
    api.ok("PATCH", &extra_path, json!({ "archived": true }))
        .await;
    api.ok("DELETE", &extra_path, NONE).await;
    api.fails(404, "GET", &extra_path, NONE).await;

    // Mistakes.
    for bad in [
        json!({}),
        json!({ "content": " " }),
        json!({ "content": "x", "titel": "y" }),
        json!({ "content": "x", "title": "y" }),
        json!({ "title": " " }),
        json!({ "content": "x", "due_time": "09:00" }),
        json!({ "content": "x", "due_date": "2026-02-30" }),
        json!({ "content": "x", "priority": 5 }),
    ] {
        api.fails(400, "POST", "/tasks", bad).await;
    }
    api.fails(400, "PATCH", &path, json!({ "recurrence": "sometimes" }))
        .await;
    let task_id = path.trim_start_matches("/tasks/");
    let query = format!("/activity?project_id={project}&task_id={task_id}&limit=200");
    let activity = api.ok("GET", &query, NONE).await;
    let items = activity["items"].as_array().unwrap();
    assert_eq!(items.last().unwrap()["kind"], "added");
    assert_eq!(items[0]["user"]["name"], "anna");
    api.fails(400, "GET", "/activity?limit=0", NONE).await;
    api.ok("DELETE", &path, NONE).await;
    for path in [path, child] {
        api.fails(404, "GET", &path, NONE).await;
    }

    // Nothing in the spec was left out.
    let mut all = BTreeSet::new();
    for (path, operations) in api.spec["paths"].as_object().unwrap() {
        for method in operations.as_object().unwrap().keys() {
            if method != "parameters" {
                all.insert(format!("{} {path}", method.to_uppercase()));
            }
        }
    }
    assert_eq!(*api.used.borrow(), all);
}

#[tokio::test]
async fn details_in_the_content() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let home = anna.project("Home").await;
    let input = json!({ "name": "Chores" });
    let path = format!("/projects/{home}/sections");
    let section = anna.ok("POST", &path, input).await;
    let zone = json!({ "settings": { "timezone": "Pacific/Kiritimati" } });
    anna.ok("PATCH", "/me", zone).await;
    let api = Api::new(&mut anna, json!({ "name": "All", "access": "write" })).await;
    let add = async |input: Value| api.ok("POST", "/tasks", input).await;

    // Fourteen hours ahead of UTC.
    let today = || (chrono::Utc::now() + chrono::Duration::hours(14)).date_naive();
    let before = today();
    let task =
        add(json!({ "content": "Mop today p2 @wet #home /chores +anna", "labels": ["floor"] }))
            .await;
    let due = task["due_date"].as_str().unwrap();
    assert!(due == before.to_string() || due == today().to_string());
    assert_eq!(task["content"], "Mop");
    assert_eq!(task["priority"], 2);
    assert_eq!(task["labels"], json!(["floor", "wet"]));
    assert_eq!(task["project_id"], home);
    assert_eq!(task["section_id"], section["id"]);
    assert!(task["assignee_id"].is_string());
    let task = add(json!({ "content": "Mop every monday at 9" })).await;
    assert_eq!(task["recurrence"], "FREQ=WEEKLY;BYDAY=MO");
    assert_eq!(task["due_time"], "09:00");

    // A title is left alone, as are details that have a field.
    let task = add(json!({ "title": "Mop today p2 @wet #home" })).await;
    assert_eq!(task["content"], "Mop today p2 @wet #home");
    assert!(task["due_date"].is_null() && task["labels"] == json!([]));
    let input = json!({ "content": "Mop today at 9 p2 #home", "due_date": "2027-01-31", "priority": 1, "project_id": home });
    let task = add(input).await;
    assert_eq!(task["content"], "Mop today at 9 p2 #home");
    assert!(task["due_date"] == "2027-01-31" && task["due_time"].is_null());
    let task = add(json!({ "content": "Tomorrow" })).await;
    assert!(task["content"] == "Tomorrow" && task["due_date"].is_null());

    // Keys don't recognize names that they have no access to.
    let work = anna.project("Work").await;
    let other = json!({ "name": "Work", "access": "write", "project_ids": [work] });
    for key in [json!({ "name": "Add", "access": "add" }), other] {
        let key = Api::new(&mut anna, key).await;
        let task = json!({ "content": "Mop #home tomorrow" });
        let task = key.ok("POST", "/tasks", task).await;
        assert!(task["content"] == "Mop #home" && task["due_date"].is_string());
        assert_ne!(task["project_id"], home);
    }
}

#[tokio::test]
async fn filters_and_pages() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let api = Api::new(&mut anna, json!({ "name": "All", "access": "write" })).await;
    for day in 1..=5 {
        let labels = if day % 2 == 0 {
            json!(["even"])
        } else {
            json!([])
        };
        let task = json!({ "content": day.to_string(), "due_date": format!("2026-01-0{day}"), "labels": labels });
        api.ok("POST", "/tasks", task).await;
    }
    api.ok("POST", "/tasks", json!({ "content": "someday" }))
        .await;
    let names = async |query: &str| {
        let list = api.ok("GET", &format!("/tasks?{query}"), NONE).await;
        let items = list["items"].as_array().unwrap().iter();
        let names: Vec<_> = items
            .map(|task| task["content"].as_str().unwrap())
            .collect();
        (
            names.join(" "),
            list["next_cursor"].as_str().map(str::to_owned),
        )
    };
    assert_eq!(names("").await.0, "1 2 3 4 5 someday");
    assert_eq!(names("label=even").await.0, "2 4");
    assert_eq!(names("due_from=2026-01-04").await.0, "4 5");
    assert_eq!(names("due_to=2026-01-02").await.0, "1 2");
    let (first, cursor) = names("limit=4").await;
    assert_eq!(first, "1 2 3 4");
    let rest = names(&format!("limit=4&cursor={}", cursor.unwrap())).await;
    assert_eq!(rest, ("5 someday".to_owned(), None));
    assert_eq!(names("limit=6").await.1, None);
    for (order, expected) in [
        ("-created", ["someday 5 4 3", "2 1"]),
        ("due", ["1 2 3 4", "5 someday"]),
        ("priority", ["1 2 3 4", "5 someday"]),
    ] {
        let (first, cursor) = names(&format!("limit=4&order={order}")).await;
        let cursor = cursor.unwrap().replace(' ', "%20");
        let rest = names(&format!("limit=4&order={order}&cursor={cursor}")).await;
        assert_eq!([first, rest.0], expected, "{order}");
    }
    assert_eq!(names("search=SOME").await.0, "someday");
    assert_eq!(names("search=%25").await.0, "");
    assert_eq!(names("assignee_id=me").await.0, "");
    assert_eq!(
        names("assignee_id=none&priority=4&due_to=2026-01-01")
            .await
            .0,
        "1"
    );
    for bad in ["limit=0", "limit=201", "due_to=tomorrow", "colour=red"] {
        api.fails(400, "GET", &format!("/tasks?{bad}"), NONE).await;
    }
}

#[tokio::test]
async fn keys_are_limited() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let (home, work) = (anna.project("Home").await, anna.project("Work").await);
    let secret = anna
        .task(json!({ "content": "Secret", "project_id": work }))
        .await;
    let path = format!("/projects/{work}/sections");
    let section = anna.ok("POST", &path, json!({ "name": "x" })).await;
    let section = id(&section);
    let path = format!("/tasks/{secret}/comments");
    let comment = anna.ok("POST", &path, json!({ "content": "x" })).await;
    let comment = id(&comment);
    let secret = format!("/tasks/{secret}");
    let add = json!({ "content": "New" });

    // Only add, without seeing anything.
    let key = Api::new(&mut anna, json!({ "name": "Add", "access": "add" })).await;
    let added = key.ok("POST", "/tasks", add.clone()).await;
    let path = format!("/tasks/{}", id(&added));
    for path in ["/tasks", "/projects", &path, &secret] {
        key.fails(403, "GET", path, NONE).await;
    }
    key.fails(403, "DELETE", &path, NONE).await;
    key.fails(403, "PATCH", &path, json!({})).await;
    key.fails(
        403,
        "POST",
        &format!("{path}/comments"),
        json!({ "content": "x" }),
    )
    .await;
    let id_of_secret = secret.strip_prefix("/tasks/").unwrap();
    key.fails(
        403,
        "POST",
        "/tasks",
        json!({ "content": "x", "parent_id": id_of_secret }),
    )
    .await;
    let (status, value) = key
        .call(
            "POST",
            "/tasks",
            json!({ "content": "x", "id": id_of_secret }),
        )
        .await;
    assert!(status == 409 && !value.to_string().contains("Secret"));

    // Only read.
    let key = Api::new(&mut anna, json!({ "name": "Read", "access": "read" })).await;
    key.ok("GET", &secret, NONE).await;
    key.fails(403, "POST", "/tasks", add.clone()).await;
    key.fails(403, "POST", &format!("{secret}/complete"), NONE)
        .await;
    key.fails(403, "POST", "/projects", json!({ "name": "x" }))
        .await;

    // Only one project, for everything there is.
    let input = json!({ "name": "Home", "access": "write", "project_ids": [home] });
    let key = Api::new(&mut anna, input).await;
    let task = key.ok("POST", "/tasks", add.clone()).await;
    assert_eq!(task["project_id"], home);
    let own = format!("/tasks/{}", id(&task));
    let count = async |path: &str| {
        let list = key.ok("GET", path, NONE).await;
        list["items"].as_array().unwrap().len()
    };
    assert_eq!((count("/tasks").await, count("/projects").await), (1, 1));
    for path in [
        &secret,
        &format!("/projects/{work}"),
        &format!("/projects/{work}/members"),
        &format!("/sections?project_id={work}"),
        &format!("/tasks?project_id={work}"),
        &format!("{secret}/comments"),
    ] {
        key.fails(404, "GET", path, NONE).await;
    }
    let to_work = json!({ "content": "x", "project_id": work });
    for (method, path, body) in [
        ("POST", "/tasks", to_work.clone()),
        (
            "POST",
            "/tasks",
            json!({ "content": "x", "parent_id": id_of_secret }),
        ),
        (
            "POST",
            "/sections",
            json!({ "name": "x", "project_id": work }),
        ),
        ("PATCH", &own, json!({ "project_id": work })),
        ("PATCH", &own, json!({ "parent_id": id_of_secret })),
        ("PATCH", &secret, json!({ "content": "x" })),
        (
            "PATCH",
            &format!("/projects/{work}"),
            json!({ "name": "x" }),
        ),
        ("DELETE", &format!("/projects/{work}"), NONE),
        ("DELETE", &format!("/comments/{comment}"), NONE),
        ("DELETE", &format!("/sections/{section}"), NONE),
        ("DELETE", &secret, NONE),
        ("POST", &format!("{secret}/complete"), NONE),
        ("POST", &format!("{secret}/reopen"), NONE),
        (
            "POST",
            &format!("{secret}/comments"),
            json!({ "content": "x" }),
        ),
    ] {
        key.fails(404, method, path, body).await;
    }
    key.fails(403, "POST", "/projects", json!({ "name": "x" }))
        .await;
    // Once the project is gone the key is worth nothing, not everything.
    anna.ok("DELETE", &format!("/projects/{home}"), NONE).await;
    assert_eq!((count("/tasks").await, count("/projects").await), (0, 0));
    key.fails(400, "POST", "/tasks", add).await;
}

#[tokio::test]
async fn managing_keys() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", NONE).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let project = anna.project("Home").await;

    for bad in [
        json!({ "name": "", "access": "read" }),
        json!({ "name": "x", "access": "read", "expires_at": 1000 }),
        json!({ "name": "x", "access": "read", "project_ids": [] }),
    ] {
        assert_eq!(
            anna.call("POST", "/me/keys", bad).await.0,
            StatusCode::BAD_REQUEST
        );
    }
    // Not for projects of others.
    let input = json!({ "name": "x", "access": "read", "project_ids": [project] });
    assert_eq!(
        ben.call("POST", "/me/keys", input.clone()).await.0,
        StatusCode::NOT_FOUND
    );

    let key = Api::new(&mut anna, input).await;
    key.ok("GET", "/key", NONE).await;
    let keys = anna.ok("GET", "/me/keys", NONE).await;
    assert_eq!(keys[0]["project_ids"], json!([project]));
    assert!(keys[0]["last_used_at"].is_i64());
    assert!(!keys.to_string().contains(&key.token));

    // Others can't delete it.
    let path = format!("/me/keys/{}", id(&keys[0]));
    ben.ok("DELETE", &path, NONE).await;
    key.ok("GET", "/key", NONE).await;
    anna.ok("DELETE", &path, NONE).await;
    key.fails(401, "GET", "/key", NONE).await;

    // It expires.
    let soon = wobbo_now() + 300;
    let input = json!({ "name": "x", "access": "read", "expires_at": soon });
    let key = Api::new(&mut anna, input).await;
    key.ok("GET", "/key", NONE).await;
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    key.fails(401, "GET", "/key", NONE).await;

    // It is of no use when the account is disabled, nor outside of this API.
    let key = Api::new(&mut ben, json!({ "name": "x", "access": "write" })).await;
    let state = ben.ok("GET", "/state", NONE).await;
    let user = format!("/admin/users/{}", id(&state["user"]));
    let request =
        Request::get("/api/state").header(header::AUTHORIZATION, format!("Bearer {}", key.token));
    let response = server
        .0
        .clone()
        .oneshot(request.body(Body::empty()).unwrap())
        .await;
    assert_eq!(response.unwrap().status(), StatusCode::UNAUTHORIZED);
    anna.ok("PATCH", &user, json!({ "disabled": true })).await;
    key.fails(401, "GET", "/key", NONE).await;
}

fn wobbo_now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// Mistakes that never reach a handler have the same format.
#[tokio::test]
async fn errors_have_one_format() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let key = Api::new(&mut anna, json!({ "name": "x", "access": "write" })).await;
    for (method, path, body, status, code) in [
        ("GET", "/nothing", "", 404, "not_found"),
        ("PUT", "/tasks", "", 405, "method_not_allowed"),
        ("POST", "/tasks", "{", 400, "invalid_request"),
        ("POST", "/tasks", "[]", 400, "invalid_request"),
    ] {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::AUTHORIZATION, format!("bearer {}", key.token))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status().as_u16(), status);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let body: Map<String, Value> = serde_json::from_slice(&body).unwrap();
        assert_eq!(body["error"]["code"], code);
        assert!(!body["error"]["message"].as_str().unwrap().is_empty());
    }
    let request = Request::get("/api/v1/tasks").body(Body::empty()).unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
    // The spec itself needs no key.
    let request = Request::get("/api/v1/openapi.json")
        .body(Body::empty())
        .unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn tasks_that_wait() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let project = anna.project("Home").await;
    let hidden = anna.task(json!({ "content": "Hidden" })).await;
    let key = json!({ "name": "x", "access": "write", "project_ids": [project] });
    let key = Api::new(&mut anna, key).await;
    let first = key
        .ok("POST", "/tasks", json!({ "content": "First" }))
        .await;
    let new = json!({ "content": "Second wait until 2099-01-05", "waits_for": first["id"] });
    let second = key.ok("POST", "/tasks", new).await;
    assert_eq!(second["content"], "Second");
    assert_eq!(second["wait_until"], "2099-01-05");
    assert_eq!(second["waits_for"], first["id"]);
    let path = format!("/tasks/{}", id(&second));
    let changed = key.ok("PATCH", &path, json!({ "wait_until": null })).await;
    assert_eq!(
        [&changed["wait_until"], &changed["waits_for"]],
        [&NONE, &first["id"]]
    );
    // Says nothing about tasks that the key has no access to.
    key.fails(404, "PATCH", &path, json!({ "waits_for": hidden }))
        .await;
    let add = json!({ "name": "y", "access": "add", "project_ids": [project] });
    let add = Api::new(&mut anna, add).await;
    let new = json!({ "content": "Third", "waits_for": first["id"] });
    add.fails(403, "POST", "/tasks", new).await;
}

/// Sending a request again gives the same answer, without doing it twice.
#[tokio::test]
async fn sending_again() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let api = Api::new(&mut anna, json!({ "name": "x", "access": "write" })).await;
    let send = async |name: &str, body: &str| {
        let request = Request::post("/api/v1/tasks")
            .header(header::AUTHORIZATION, format!("Bearer {}", api.token))
            .header(header::CONTENT_TYPE, "application/json")
            .header("idempotency-key", name)
            .body(Body::from(body.to_owned()))
            .unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        let headers = response.headers().clone();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, bytes)
    };
    let first = send("a", r#"{"title": "One"}"#).await;
    let again = send("a", r#"{"title": "One"}"#).await;
    assert_eq!((first.0, &first.2), (201, &again.2));
    assert_eq!(again.0, 201);
    assert_eq!(again.1["idempotency-replayed"], "true");
    assert_eq!(again.1["ratelimit-remaining"], "998");
    assert_eq!(send("a", r#"{"title": "Two"}"#).await.0, 409);
    // A mistake can be corrected.
    assert_eq!(send("b", "{}").await.0, 400);
    assert_eq!(send("b", r#"{"title": "Two"}"#).await.0, 201);
    let tasks = api.ok("GET", "/tasks", NONE).await;
    assert_eq!(tasks["items"].as_array().unwrap().len(), 2);
}

/// SQLite only knows upper and lower case of plain letters.
#[tokio::test]
async fn searching_in_any_language() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let api = Api::new(&mut anna, json!({ "name": "x", "access": "write" })).await;
    for title in ["Zoë bellen", "Zoo bellen", "ÜBEN", "Uben", "Naar Zoë"] {
        api.ok("POST", "/tasks", json!({ "title": title })).await;
    }
    let names = async |query: &str| {
        let query = query.replace('ë', "%C3%AB").replace('ü', "%C3%BC");
        let list = api.ok("GET", &format!("/tasks?{query}"), NONE).await;
        let items = list["items"].as_array().unwrap().iter();
        let names = items.map(|task| task["content"].as_str().unwrap());
        let cursor = list["next_cursor"].as_str().map(str::to_owned);
        (names.collect::<Vec<_>>().join(", "), cursor)
    };
    assert_eq!(names("search=zoë").await.0, "Zoë bellen, Naar Zoë");
    assert_eq!(names("search=üben").await.0, "ÜBEN");
    assert_eq!(names("search=ë").await.0, "Zoë bellen, Naar Zoë");
    // What doesn't match is not on a page either.
    let (first, cursor) = names("search=ë&limit=1").await;
    assert_eq!(first, "Zoë bellen");
    let rest = names(&format!("search=ë&limit=1&cursor={}", cursor.unwrap())).await;
    assert_eq!(rest, ("Naar Zoë".to_owned(), None));
}

/// The answer would be a task that isn't there.
#[tokio::test]
async fn ids_of_deleted_tasks_stay_taken() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let api = Api::new(&mut anna, json!({ "name": "x", "access": "write" })).await;
    let task = json!({ "id": uuid::Uuid::now_v7().to_string(), "title": "One" });
    let path = format!("/tasks/{}", task["id"].as_str().unwrap());
    api.ok("POST", "/tasks", task.clone()).await;
    api.ok("DELETE", &path, NONE).await;
    api.fails(409, "POST", "/tasks", task).await;
}

#[tokio::test]
async fn words_for_features_that_are_off_stay() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let api = Api::new(&mut anna, json!({ "name": "Test", "access": "write" })).await;
    let add = async |content: &str| {
        let task = api
            .ok("POST", "/tasks", json!({ "content": content }))
            .await;
        (task["content"].clone(), task["recurrence"].clone())
    };
    let (waiting, chore) = ("Paint wait until 2099-01-05", "Mop every ~2 weeks");
    assert_eq!(add(waiting).await.0, "Paint");
    assert!(add(chore).await.1.to_string().contains("FLEX=1"));
    let off = json!({ "settings": { "feature_waiting": false, "feature_chores": false } });
    anna.ok("PATCH", "/me", off).await;
    assert_ne!(add(waiting).await.0, "Paint");
    let (content, recurrence) = add(chore).await;
    assert_eq!(content, "Mop");
    assert!(!recurrence.to_string().contains("FLEX"), "{recurrence}");
}
