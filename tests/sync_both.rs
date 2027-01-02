//! Syncing both ways, with an imitation of the other app that does what we send.

mod common;

use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::{Arc, Mutex},
};

use axum::{
    Form, Json, Router, extract::State, http::StatusCode, response::IntoResponse, routing::post,
};
use common::{Client, Server, app_with};
use serde_json::{Value, json};
use wobbo::App;

#[derive(Clone, Default)]
struct Other(Arc<Mutex<Inner>>);

#[derive(Default)]
struct Inner {
    version: i64,
    next: i64,
    /// By kind and ID, with the version that it last changed in.
    things: BTreeMap<(&'static str, String), (i64, Value)>,
    /// Commands that were done, by ID.
    done: HashSet<String>,
    /// All that did something, in order.
    log: Vec<(String, Value)>,
    /// Do what is asked, but answer with an error.
    lose_answer: bool,
    /// Don't tell the IDs of what is new.
    no_ids: bool,
    refuse: Option<Value>,
    /// People, and who is in which project.
    people: [Value; 2],
    status: Option<u16>,
}

impl Inner {
    fn put(&mut self, kind: &'static str, id: &str, thing: Value) {
        self.version += 1;
        let version = self.version;
        self.things.insert((kind, id.to_owned()), (version, thing));
    }

    fn get(&self, id: &str) -> Option<Value> {
        let found = self.things.get(&("items", id.to_owned()));
        found.map(|(_, thing)| thing.clone())
    }

    fn set(&mut self, id: &str, change: Value) {
        let mut thing = self.get(id).unwrap();
        for (name, value) in change.as_object().unwrap() {
            thing[name] = value.clone();
        }
        self.put("items", id, thing);
    }

    fn below(&self, id: &str) -> Vec<String> {
        let mut ids = vec![id.to_owned()];
        let mut index = 0;
        while let Some(parent) = ids.get(index).cloned() {
            for ((kind, id), (_, thing)) in &self.things {
                if *kind == "items" && thing["parent_id"] == parent.as_str() && !ids.contains(id) {
                    ids.push(id.clone());
                }
            }
            index += 1;
        }
        ids
    }

    fn new_id(&mut self) -> String {
        self.next += 1;
        format!("r{}", self.next)
    }

    fn command(&mut self, command: &Value, ids: &mut serde_json::Map<String, Value>) -> Value {
        let uuid = command["uuid"].as_str().unwrap().to_owned();
        if self.done.contains(&uuid) {
            return json!("ok");
        }
        if let Some(problem) = &self.refuse {
            return problem.clone();
        }
        let mut args = command["args"].clone();
        for name in ["id", "project_id", "section_id", "parent_id", "item_id"] {
            if let Some(real) = args[name].as_str().and_then(|id| ids.get(id)) {
                args[name] = real.clone();
            }
        }
        let missing =
            json!({ "error": "Not found", "error_tag": "ITEM_NOT_FOUND", "http_code": 404 });
        let kind = command["type"].as_str().unwrap();
        let id = args["id"].as_str().unwrap_or_default().to_owned();
        let is_there = self.get(&id).is_some_and(|item| item["is_deleted"] != true);
        if kind.starts_with("item_") && kind != "item_add" && !is_there {
            return missing;
        }
        match kind {
            "project_add" | "section_add" | "item_add" | "note_add" => {
                let id = self.new_id();
                args["id"] = json!(id);
                let table = match kind {
                    "project_add" => "projects",
                    "section_add" => "sections",
                    "note_add" => "notes",
                    _ => "items",
                };
                if table == "items" {
                    let full = item(&id, "", "");
                    for (name, value) in full.as_object().unwrap() {
                        if args[name].is_null() {
                            args[name] = value.clone();
                        }
                    }
                    if let Some(parent) = args["parent_id"].as_str() {
                        let parent = self.get(parent);
                        if parent.is_none_or(|parent| parent["project_id"] != args["project_id"]) {
                            return missing;
                        }
                    }
                }
                self.put(table, &id, args.clone());
                ids.insert(command["temp_id"].as_str().unwrap().into(), json!(id));
            }
            "item_update" | "item_update_date_complete" => {
                for name in ["is_forward", "reset_subtasks", "id"] {
                    args.as_object_mut().unwrap().remove(name);
                }
                self.set(&id, args.clone());
            }
            "item_move" => {
                let ids = self.below(&id);
                let mut place = json!({ "parent_id": null, "section_id": null });
                if let Some(parent) = args["parent_id"].as_str() {
                    let parent = self.get(parent).unwrap();
                    place["parent_id"] = parent["id"].clone();
                    place["project_id"] = parent["project_id"].clone();
                } else if let Some(section) = args["section_id"].as_str() {
                    let section = &self.things[&("sections", section.to_owned())].1;
                    place["section_id"] = section["id"].clone();
                    place["project_id"] = section["project_id"].clone();
                } else {
                    place["project_id"] = args["project_id"].clone();
                }
                let project = place["project_id"].clone();
                self.set(&id, place);
                for id in &ids[1..] {
                    self.set(id, json!({ "project_id": project }));
                }
            }
            "item_complete" => {
                for id in self.below(&id) {
                    self.set(&id, json!({ "checked": true }));
                }
            }
            "item_close" => {
                assert_eq!(self.get(&id).unwrap()["due"]["is_recurring"], true);
                let mut due = self.get(&id).unwrap()["due"].clone();
                due["date"] = json!("2027-05-05");
                self.set(&id, json!({ "due": due }));
            }
            "item_uncomplete" => {
                let mut next = Some(id);
                while let Some(id) = next {
                    self.set(&id, json!({ "checked": false }));
                    next = self.get(&id).unwrap()["parent_id"]
                        .as_str()
                        .map(str::to_owned);
                }
            }
            "item_delete" => {
                for id in self.below(&id) {
                    self.set(&id, json!({ "is_deleted": true }));
                }
            }
            other => panic!("unknown command {other}"),
        }
        self.done.insert(uuid);
        self.log.push((kind.to_owned(), args));
        json!("ok")
    }

    fn open(&self) -> Vec<Value> {
        let items = self.things.iter().filter(|((kind, _), _)| *kind == "items");
        items
            .map(|(_, (_, item))| item.clone())
            .filter(|item| item["checked"] != true && item["is_deleted"] != true)
            .collect()
    }
}

async fn answer(
    State(other): State<Other>,
    headers: axum::http::HeaderMap,
    Form(form): Form<BTreeMap<String, String>>,
) -> axum::response::Response {
    // Another key is of someone else.
    let key = headers["authorization"].to_str().unwrap().to_owned();
    let account = match key.strip_prefix("Bearer key-") {
        Some(name) => json!({ "id": name, "email": format!("{name}@example.com") }),
        None => json!({ "id": "me", "email": "anna@example.net" }),
    };
    let mut other = other.0.lock().unwrap();
    if let Some(status) = other.status {
        return (StatusCode::from_u16(status).unwrap(), "no").into_response();
    }
    if let Some(commands) = form.get("commands") {
        let commands: Vec<Value> = serde_json::from_str(commands).unwrap();
        assert!(commands.len() <= 100);
        let mut ids = serde_json::Map::new();
        let mut status = serde_json::Map::new();
        for command in &commands {
            let result = other.command(command, &mut ids);
            status.insert(command["uuid"].as_str().unwrap().into(), result);
        }
        if std::mem::take(&mut other.lose_answer) {
            return (StatusCode::BAD_GATEWAY, "lost").into_response();
        }
        if std::mem::take(&mut other.no_ids) {
            ids.clear();
        }
        return Json(json!({ "sync_status": status, "temp_id_mapping": ids })).into_response();
    }
    let since = form["sync_token"].parse::<i64>().ok();
    let mut answer = json!({
        "sync_token": other.version.to_string(),
        "user": account,
    });
    for kind in ["projects", "sections", "items", "notes"] {
        let things = other.things.iter().filter(|((k, _), _)| *k == kind);
        let things = things.filter(|(_, (version, thing))| match since {
            Some(since) => *version > since,
            None => thing["is_deleted"] != true && thing["checked"] != true,
        });
        answer[kind] = things.map(|(_, (_, thing))| thing.clone()).collect();
    }
    if since.is_none() && !other.people[0].is_null() {
        answer["collaborators"] = other.people[0].clone();
        answer["collaborator_states"] = other.people[1].clone();
    }
    Json(answer).into_response()
}

fn item(id: &str, project: &str, name: &str) -> Value {
    json!({ "id": id, "project_id": project, "content": name, "description": "", "priority": 1,
        "due": null, "deadline": null, "section_id": null, "parent_id": null,
        "responsible_uid": null, "labels": [], "checked": false, "is_deleted": false })
}

/// With projects p and q there, and these tasks in p.
async fn start(names: &[&str]) -> (App, Server, Other) {
    let other = Other::default();
    {
        let mut inner = other.0.lock().unwrap();
        inner.put(
            "projects",
            "in",
            json!({ "id": "in", "name": "Inbox", "inbox_project": true }),
        );
        inner.put("projects", "p", json!({ "id": "p", "name": "Garden" }));
        inner.put("projects", "q", json!({ "id": "q", "name": "Work" }));
        for name in names {
            let id = name.to_lowercase();
            inner.put("items", &id, item(&id, "p", name));
        }
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new().route("/sync", post(answer));
    let router = router.with_state(other.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let app = app_with(|config| config.sync_api = url).await;
    (app.clone(), Server(app.router()), other)
}

async fn set_up(client: &mut Client<'_>, change: Value) {
    let mut input = json!({ "token": "secret", "projects": ["p", "q", "in"], "new_projects": false,
        "deletes": true, "direction": "both", "deletes_there": true });
    for (name, value) in change.as_object().unwrap() {
        input[name] = value.clone();
    }
    client.ok("PUT", "/me/sync", input).await;
}

/// Sync a few times without waiting, to hear what became of what was sent.
async fn settle(app: &App) {
    for _ in 0..4 {
        for sql in [
            "UPDATE sync_queue SET at = 0",
            "UPDATE account_syncs SET next_at = 0",
        ] {
            sqlx::query(sql).execute(&app.db).await.unwrap();
        }
        app.sync_now().await.unwrap();
    }
}

async fn tasks(client: &mut Client<'_>) -> Vec<Value> {
    let state = client.ok("GET", "/state", Value::Null).await;
    // Completed ones are part of it as long as what they belong to is open.
    let open = state["tasks"].as_array().unwrap().iter();
    open.filter(|task| task["completed_at"].is_null())
        .cloned()
        .collect()
}

async fn task(client: &mut Client<'_>, name: &str) -> Value {
    let tasks = tasks(client).await;
    let found = tasks.into_iter().find(|task| task["content"] == name);
    found.unwrap_or_else(|| panic!("there is no {name}"))
}

async fn change(client: &mut Client<'_>, name: &str, change: Value) {
    let id = task(client, name).await["id"].clone();
    let path = format!("/tasks/{}", id.as_str().unwrap());
    client.ok("PATCH", &path, change).await;
}

async fn delete(client: &mut Client<'_>, name: &str) -> String {
    let id = task(client, name).await["id"].as_str().unwrap().to_owned();
    let path = format!("/tasks/{id}");
    client.ok("DELETE", &path, Value::Null).await;
    id
}

async fn state_of(client: &mut Client<'_>) -> Value {
    client.ok("GET", "/me/sync", Value::Null).await
}

impl Other {
    /// Change something there.
    fn with<T>(&self, change: impl FnOnce(&mut Inner) -> T) -> T {
        change(&mut self.0.lock().unwrap())
    }

    fn named(&self, name: &str) -> Value {
        let found = self.0.lock().unwrap().open();
        let mut found = found.into_iter().filter(|item| item["content"] == name);
        let item = found.next().unwrap_or_default();
        assert!(found.next().is_none(), "{name} is there twice");
        item
    }

    fn names(&self) -> Vec<String> {
        let open = self.0.lock().unwrap().open();
        let names = open.iter().map(|item| item["content"].as_str().unwrap());
        let mut names: Vec<_> = names.map(str::to_owned).collect();
        names.sort();
        names
    }

    fn log(&self) -> Vec<String> {
        let log = std::mem::take(&mut self.0.lock().unwrap().log);
        log.into_iter().map(|(kind, _)| kind).collect()
    }
}

#[tokio::test]
async fn sends_only_what_changed() {
    let (app, server, other) = start(&["Rake", "Water"]).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    assert_eq!(other.log(), [""; 0]);

    // New, with everything that it can have.
    let rake = task(&mut anna, "Rake").await;
    let project = &rake["project_id"];
    let path = format!("/projects/{}/sections", project.as_str().unwrap());
    let section = anna.ok("POST", &path, json!({ "name": "Later" })).await;
    let new = json!({ "content": "Mow", "project_id": project, "section_id": section["id"],
        "priority": 1, "labels": ["outside"], "description": "All of it",
        "due_date": "2027-03-01", "due_time": "09:30", "recurrence": "FREQ=WEEKLY;INTERVAL=2" });
    let mow = anna.ok("POST", "/tasks", new).await;
    let part = json!({ "content": "Edges", "parent_id": mow["id"] });
    anna.ok("POST", "/tasks", part).await;
    let path = format!("/tasks/{}/comments", mow["id"].as_str().unwrap());
    anna.ok("POST", &path, json!({ "content": "With care" }))
        .await;
    settle(&app).await;
    let there = other.named("Mow");
    assert_eq!(there["priority"], 4);
    assert_eq!(there["description"], "All of it");
    assert_eq!(there["labels"], json!(["outside"]));
    assert_eq!(there["due"]["date"], "2027-03-01T09:30:00");
    assert_eq!(there["due"]["string"], "every 2 weeks at 09:30");
    assert_eq!(other.named("Edges")["parent_id"], there["id"]);
    let mut log = other.log();
    log.sort();
    assert_eq!(log, ["item_add", "item_add", "note_add", "section_add"]);
    // Nothing more, and nothing twice.
    settle(&app).await;
    assert_eq!(other.log(), [""; 0]);
    assert_eq!(tasks(&mut anna).await.len(), 4);

    // One field each, on both sides.
    change(&mut anna, "Rake", json!({ "priority": 2 })).await;
    other.with(|inner| {
        inner.set("rake", json!({ "content": "Rake it", "labels": ["tools"] }));
    });
    settle(&app).await;
    let (here, there) = (task(&mut anna, "Rake it").await, other.named("Rake it"));
    assert_eq!(
        (&here["priority"], &there["priority"]),
        (&json!(2), &json!(3))
    );
    assert_eq!(
        (&here["labels"], &there["labels"]),
        (&json!(["tools"]), &json!(["tools"]))
    );

    // The same field: theirs stays.
    change(&mut anna, "Water", json!({ "content": "Mine" })).await;
    other
        .0
        .lock()
        .unwrap()
        .set("water", json!({ "content": "Theirs" }));
    settle(&app).await;
    assert_eq!(task(&mut anna, "Theirs").await["content"], "Theirs");
    assert_eq!(other.named("Theirs")["id"], "water");
    other.log();

    // Completing one that repeats, moving, completing and reopening.
    let id = mow["id"].as_str().unwrap();
    let today = json!({ "today": "2027-03-01" });
    anna.ok("POST", &format!("/tasks/{id}/complete"), today.clone())
        .await;
    settle(&app).await;
    assert_eq!(other.named("Mow")["due"]["date"], "2027-03-15T09:30:00");
    assert_eq!(other.log(), ["item_update_date_complete"]);
    change(&mut anna, "Rake it", json!({ "parent_id": id })).await;
    settle(&app).await;
    assert_eq!(
        other.named("Rake it")["parent_id"],
        other.named("Mow")["id"]
    );
    let water = task(&mut anna, "Theirs").await["id"].clone();
    let path = format!("/tasks/{}", water.as_str().unwrap());
    anna.ok("POST", &format!("{path}/complete"), today).await;
    settle(&app).await;
    assert_eq!(other.names(), ["Edges", "Mow", "Rake it"]);
    anna.ok("POST", &format!("{path}/reopen"), json!({})).await;
    settle(&app).await;
    assert_eq!(other.names(), ["Edges", "Mow", "Rake it", "Theirs"]);
    assert_eq!(tasks(&mut anna).await.len(), 4);
}

#[tokio::test]
async fn deletes_there_only_with_proof() {
    let (app, server, other) = start(&["A", "B", "C", "D", "E", "F", "G", "H", "I", "J"]).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({ "deletes_there": false })).await;
    settle(&app).await;
    delete(&mut anna, "A").await;
    settle(&app).await;
    assert_eq!(other.names().len(), 10);

    // Not right away, as someone can undo it.
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    let id = delete(&mut anna, "B").await;
    settle(&app).await;
    assert_eq!(other.names().len(), 10);
    anna.ok("POST", &format!("/tasks/{id}/restore"), json!({}))
        .await;
    let later = async || {
        let sql = "UPDATE deleted_tasks SET deleted_at = 1";
        sqlx::query(sql).execute(&app.db).await.unwrap();
        settle(&app).await;
    };
    later().await;
    assert_eq!(other.names().len(), 10);
    delete(&mut anna, "B").await;
    later().await;
    assert!(!other.names().contains(&"B".into()));
    // Restoring it adds it there again.
    anna.ok("POST", &format!("/tasks/{id}/restore"), json!({}))
        .await;
    settle(&app).await;
    assert_ne!(other.named("B")["id"], "b");

    // With something in it that is still here, because it was added since.
    delete(&mut anna, "C").await;
    let mut part = item("new", "p", "New");
    part["parent_id"] = json!("c");
    other.0.lock().unwrap().put("items", "new", part);
    later().await;
    assert_eq!(other.named("New")["parent_id"], "c");
    assert_eq!(other.named("C")["id"], "c");

    // Emptying the trash, or deleting or leaving the project, is no reason.
    delete(&mut anna, "D").await;
    anna.ok("DELETE", "/trash", Value::Null).await;
    later().await;
    let project = task(&mut anna, "E").await["project_id"].clone();
    let path = format!("/projects/{}", project.as_str().unwrap());
    let before = other.names();
    assert!(before.contains(&"D".into()));
    anna.ok("DELETE", &path, Value::Null).await;
    later().await;
    assert_eq!(other.names(), before);
}

#[tokio::test]
async fn asks_before_much_changes_there() {
    let names: Vec<_> = (0..60).map(|i| format!("Task {i}")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let (app, server, other) = start(&names).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    for i in 0..60 {
        delete(&mut anna, &format!("Task {i}")).await;
    }
    sqlx::query("UPDATE deleted_tasks SET deleted_at = 1")
        .execute(&app.db)
        .await
        .unwrap();
    settle(&app).await;
    assert_eq!(other.names().len(), 60);
    let status = state_of(&mut anna).await;
    assert_eq!(status["state"], "held");
    assert_eq!(status["asked_there"]["deleted"], 60);
    let problem = status["problem"].as_str().unwrap();
    assert!(problem.starts_with("Changes here would delete 60 tasks there, such as “Task"));
    // Not that, and nothing else gets lost.
    anna.ok("PATCH", "/me/sync", json!({ "action": "keep" }))
        .await;
    settle(&app).await;
    assert_eq!(other.names().len(), 60);
    assert_eq!(state_of(&mut anna).await["state"], "on");

    // Completing too, which is fine this time.
    let (app, server, other) = start(&names).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    for i in 0..60 {
        let id = task(&mut anna, &format!("Task {i}")).await["id"].clone();
        let path = format!("/tasks/{}/complete", id.as_str().unwrap());
        anna.ok("POST", &path, json!({ "today": "2027-01-01" }))
            .await;
    }
    settle(&app).await;
    assert_eq!(other.names().len(), 60);
    assert_eq!(state_of(&mut anna).await["state"], "held");
    anna.ok("PATCH", "/me/sync", json!({ "action": "confirm" }))
        .await;
    settle(&app).await;
    assert_eq!(state_of(&mut anna).await["state"], "on");
    assert_eq!(other.names(), [""; 0]);
}

#[tokio::test]
async fn never_adds_anything_twice() {
    for (lose_answer, no_ids) in [(true, false), (false, true), (true, true)] {
        let (app, server, other) = start(&["Rake"]).await;
        let mut anna = server.register("anna", None).await;
        set_up(&mut anna, json!({})).await;
        settle(&app).await;
        let project = task(&mut anna, "Rake").await["project_id"].clone();
        for name in ["One", "Two", "Three"] {
            let new = json!({ "content": name, "project_id": project });
            anna.ok("POST", "/tasks", new).await;
        }
        {
            let mut inner = other.0.lock().unwrap();
            inner.lose_answer = lose_answer;
            inner.no_ids = no_ids;
        }
        settle(&app).await;
        settle(&app).await;
        let all = ["One", "Rake", "Three", "Two"];
        assert_eq!(other.names(), all);
        assert_eq!(tasks(&mut anna).await.len(), 4);
        // They are linked after all.
        change(&mut anna, "Two", json!({ "priority": 1 })).await;
        settle(&app).await;
        assert_eq!(other.named("Two")["priority"], 4);
    }
}

#[tokio::test]
async fn adds_projects_and_only_sends() {
    let (app, server, other) = start(&["Rake"]).await;
    let mut anna = server.register("anna", None).await;
    let new = json!({ "name": "Books", "color": "purple", "layout": "board" });
    let books = anna.ok("POST", "/projects", new).await;
    let secret = json!({ "name": "Private", "color": "red", "layout": "list" });
    let secret = anna.ok("POST", "/projects", secret).await;
    for (name, project) in [("Dune", &books), ("Diary", &secret)] {
        let new = json!({ "content": name, "project_id": project["id"] });
        anna.ok("POST", "/tasks", new).await;
    }
    let found = anna
        .ok("POST", "/me/sync/look", json!({ "token": "secret" }))
        .await;
    assert_eq!(found["here"][0]["name"], "Books");
    assert_eq!(found["here"][0]["tasks"], 1);
    let chosen = json!({ "projects": ["p"], "direction": "there", "here": [books["id"]] });
    set_up(&mut anna, chosen).await;
    settle(&app).await;
    assert_eq!(other.names(), ["Dune", "Rake"]);
    let project = other.named("Dune")["project_id"].clone();
    assert_eq!(
        other.0.lock().unwrap().things[&("projects", project.as_str().unwrap().into())].1["name"],
        "Books"
    );
    // Nothing comes from there, whatever happens.
    let id = other.named("Dune")["id"].as_str().unwrap().to_owned();
    other.with(|inner| {
        inner.set(&id, json!({ "content": "Dune 2", "checked": true }));
        inner.put("items", "new", item("new", "p", "New"));
    });
    settle(&app).await;
    assert_eq!(tasks(&mut anna).await.len(), 2);
    let status = state_of(&mut anna).await;
    assert_eq!(status["direction"], "there");
    // What they deleted doesn't come back.
    other.with(|inner| {
        inner.set(&id, json!({ "is_deleted": true }));
    });
    settle(&app).await;
    change(&mut anna, "Dune", json!({ "priority": 1 })).await;
    settle(&app).await;
    assert_eq!(other.names(), ["New", "Rake"]);
}

#[tokio::test]
async fn keeps_schedules_that_only_one_knows() {
    let (app, server, other) = start(&["Rake", "Water"]).await;
    other.with(|inner| {
    let due = json!({ "date": "2027-01-05", "string": "every full moon", "is_recurring": true, "lang": "en" });
    inner.set("rake", json!({ "due": due, "description": "Mine" }));
    });
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    let rake = task(&mut anna, "Rake").await;
    assert_eq!(rake["description"], "Mine\n\nRepeats: every full moon");
    // What we added to it isn't sent.
    let text = "Yours\n\nRepeats: every full moon";
    change(
        &mut anna,
        "Rake",
        json!({ "description": text, "due_date": "2027-01-08" }),
    )
    .await;
    settle(&app).await;
    let there = other.named("Rake");
    assert_eq!(there["description"], "Yours");
    assert_eq!(there["due"]["string"], "every full moon");
    assert_eq!(there["due"]["date"], "2027-01-08");
    // The next one opens when this one is done.
    let path = format!("/tasks/{}/complete", rake["id"].as_str().unwrap());
    anna.ok("POST", &path, json!({ "today": "2027-01-08" }))
        .await;
    settle(&app).await;
    assert_eq!(task(&mut anna, "Rake").await["due_date"], "2027-05-05");

    // The same the other way.
    let rule = json!({ "due_date": "2027-02-01", "recurrence": "FREQ=WEEKLY;FLEX=1" });
    change(&mut anna, "Water", rule).await;
    settle(&app).await;
    assert_eq!(other.named("Water")["due"], json!({ "date": "2027-02-01" }));
    other
        .0
        .lock()
        .unwrap()
        .set("water", json!({ "checked": true }));
    settle(&app).await;
    let water = task(&mut anna, "Water").await;
    assert_ne!(water["due_date"], "2027-02-01");
    assert_eq!(water["recurrence"], "FREQ=WEEKLY;FLEX=1");
    assert_eq!(other.named("Water")["due"]["date"], water["due_date"]);
}

#[tokio::test]
async fn goes_on_when_something_is_refused() {
    let (app, server, other) = start(&["Rake"]).await;
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    let project = task(&mut anna, "Rake").await["project_id"].clone();
    let new = json!({ "content": "One", "project_id": project });
    anna.ok("POST", "/tasks", new).await;
    change(&mut anna, "Rake", json!({ "content": "Mine" })).await;
    let refuse = json!({ "error": "Maximum number of tasks reached", "http_code": 403 });
    other.0.lock().unwrap().refuse = Some(refuse);
    settle(&app).await;
    let status = state_of(&mut anna).await;
    assert_eq!(status["state"], "on");
    let log = status["log"].to_string();
    assert!(log.contains("“One” couldn’t be added there: Maximum number of tasks reached"));
    other.0.lock().unwrap().refuse = None;
    change(&mut anna, "One", json!({ "priority": 1 })).await;
    settle(&app).await;
    assert_eq!(other.names(), ["One", "Rake"]);

    // Someone deleted it there at the same time.
    other.with(|inner| {
        inner.things.remove(&("items", "rake".into()));
    });
    change(&mut anna, "Mine", json!({ "priority": 1 })).await;
    settle(&app).await;
    change(&mut anna, "Mine", json!({ "priority": 2 })).await;
    settle(&app).await;
    assert_eq!(other.names(), ["One"]);
    assert_eq!(tasks(&mut anna).await.len(), 2);
}

#[tokio::test]
async fn adds_new_projects_if_asked() {
    let (app, server, other) = start(&["Rake"]).await;
    let mut anna = server.register("anna", None).await;
    anna.project("Before").await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    let projects = || other.with(|inner| inner.log.clone());
    anna.project("Not asked").await;
    settle(&app).await;
    assert_eq!(projects(), []);

    set_up(&mut anna, json!({ "new_there": true })).await;
    settle(&app).await;
    assert_eq!(projects(), []);
    // Not one that is only there to change a template.
    let draft = anna.project("Trip (template)").await;
    let editing = json!({ "editing": { "template": "t", "day": "2027-01-02" } });
    anna.ok("PATCH", &format!("/projects/{draft}"), editing)
        .await;
    settle(&app).await;
    assert_eq!(projects(), []);
    // Also without tasks, and those follow.
    let books = anna.project("Books").await;
    settle(&app).await;
    assert_eq!(other.log(), ["project_add"]);
    let new = json!({ "content": "Dune", "project_id": books });
    anna.ok("POST", "/tasks", new).await;
    // Saving other choices doesn't matter, and nothing is added twice.
    set_up(
        &mut anna,
        json!({ "new_there": true, "deletes": false, "projects": ["p", "q", "in", "r1"] }),
    )
    .await;
    settle(&app).await;
    assert_eq!(other.names(), ["Dune", "Rake"]);
    assert_eq!(other.log(), ["item_add"]);
    // One that is new there comes here, and doesn't go back.
    other.with(|inner| {
        inner.put("projects", "z", json!({ "id": "z", "name": "Theirs" }));
        inner.put("items", "new", item("new", "z", "New"));
    });
    set_up(
        &mut anna,
        json!({ "new_there": true, "new_projects": true, "projects": ["p", "q", "in", "r1", "z"] }),
    )
    .await;
    settle(&app).await;
    assert!(task(&mut anna, "New").await["id"].is_string());
    assert_eq!(other.log(), [""; 0]);

    // One that someone else made isn't added when they pass it on.
    let account = anna.ok("POST", "/invites", json!({})).await;
    let mut ben = server.register("ben", account["token"].as_str()).await;
    let given = ben.project("Given").await;
    let email = json!({ "email": "anna@example.com" });
    let path = format!("/projects/{given}");
    ben.ok("POST", &format!("{path}/members"), email).await;
    let to_anna = json!({ "user_id": common::id(&anna.state().await["user"]) });
    ben.ok("PUT", &format!("{path}/owner"), to_anna).await;
    settle(&app).await;
    assert_eq!(other.log(), [""; 0]);

    // Not when nothing goes there.
    let input = json!({ "new_there": true, "direction": "here" });
    set_up(&mut anna, input).await;
    assert_eq!(state_of(&mut anna).await["new_there"], false);
}

/// It's shared there too, and both keep it in sync.
#[tokio::test]
async fn two_people_share_a_project() {
    let (app, server, other) = start(&["Rake", "Water"]).await;
    let mut anna = server.register("anna", None).await;
    let only = json!({ "projects": ["p"] });
    set_up(&mut anna, only.clone()).await;
    settle(&app).await;
    let garden = task(&mut anna, "Rake").await["project_id"].clone();
    let path = format!("/projects/{}/invites", garden.as_str().unwrap());
    let invite = anna.ok("POST", &path, json!({})).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let token = invite["token"].as_str().unwrap();
    ben.call("POST", &format!("/invites/{token}/accept"), json!({}))
        .await;
    set_up(&mut ben, only).await;
    settle(&app).await;
    assert_eq!(tasks(&mut ben).await.len(), 2);
    assert_eq!(
        state_of(&mut ben).await["projects"][0]["project_id"],
        garden
    );

    // Whoever adds, changes or completes something, it happens once.
    for (name, by_anna) in [("One", true), ("Two", false), ("Three", true)] {
        let new = json!({ "content": name, "project_id": garden });
        let client = if by_anna { &mut anna } else { &mut ben };
        client.ok("POST", "/tasks", new).await;
        if name == "Two" {
            other.0.lock().unwrap().lose_answer = true;
        }
        other.with(|inner| {
            let id = format!("their-{name}");
            inner.put("items", &id, item(&id, "p", &id));
        });
        settle(&app).await;
        settle(&app).await;
    }
    change(&mut ben, "Rake", json!({ "content": "Rake it" })).await;
    settle(&app).await;
    let water = task(&mut ben, "Water").await["id"].clone();
    let path = format!("/tasks/{}/complete", water.as_str().unwrap());
    ben.ok("POST", &path, json!({ "today": "2027-01-01" }))
        .await;
    settle(&app).await;
    let names = [
        "One",
        "Rake it",
        "Three",
        "Two",
        "their-One",
        "their-Three",
        "their-Two",
    ];
    assert_eq!(other.names(), names);
    for client in [&mut anna, &mut ben] {
        let found = tasks(client).await;
        let mut found: Vec<_> = found
            .iter()
            .map(|t| t["content"].as_str().unwrap())
            .collect();
        found.sort();
        assert_eq!(found, names);
    }
}

#[tokio::test]
async fn someone_else_takes_over_when_the_first_one_stops() {
    let (app, server, other) = start(&["Rake"]).await;
    let mut anna = server.register("anna", None).await;
    let only = json!({ "projects": ["p"] });
    set_up(&mut anna, only.clone()).await;
    settle(&app).await;
    let garden = task(&mut anna, "Rake").await["project_id"].clone();
    let garden = garden.as_str().unwrap();
    let path = format!("/projects/{garden}/invites");
    let invite = anna.ok("POST", &path, json!({})).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let token = invite["token"].as_str().unwrap();
    ben.call("POST", &format!("/invites/{token}/accept"), json!({}))
        .await;
    set_up(&mut ben, only).await;
    settle(&app).await;

    anna.ok("PATCH", "/me/sync", json!({ "action": "pause" }))
        .await;
    let new = json!({ "content": "Paused", "project_id": garden });
    ben.ok("POST", "/tasks", new).await;
    settle(&app).await;
    assert_eq!(other.names(), ["Paused", "Rake"]);
    // Not again once she continues.
    anna.ok("PATCH", "/me/sync", json!({ "action": "resume" }))
        .await;
    settle(&app).await;
    let new = json!({ "content": "Together", "project_id": garden });
    ben.ok("POST", "/tasks", new).await;
    settle(&app).await;
    settle(&app).await;
    assert_eq!(other.names(), ["Paused", "Rake", "Together"]);
    assert_eq!(tasks(&mut ben).await.len(), 3);

    // What she didn't send yet isn't lost when her sync stops. That was queued for both, and
    // his looks first.
    let new = json!({ "content": "Just before", "project_id": garden });
    ben.ok("POST", "/tasks", new).await;
    for sql in [
        "UPDATE sync_queue SET at = 0",
        "UPDATE account_syncs SET next_at = 0 WHERE user_id = (SELECT id FROM users WHERE email LIKE 'ben%')",
        "UPDATE account_syncs SET next_at = 9000000000000000 WHERE user_id <> (SELECT id FROM users WHERE email LIKE 'ben%')",
    ] {
        sqlx::query(sql).execute(&app.db).await.unwrap();
    }
    app.sync_now().await.unwrap();
    assert_eq!(other.names(), ["Paused", "Rake", "Together"]);
    for state in ["failed", "held"] {
        sqlx::query("UPDATE account_syncs SET state = $1 WHERE user_id = (SELECT id FROM users WHERE email LIKE 'anna%')")
            .bind(state)
            .execute(&app.db)
            .await
            .unwrap();
        settle(&app).await;
        let names = ["Just before", "Paused", "Rake", "Together"];
        assert_eq!(other.names(), names);
    }
    sqlx::query("UPDATE account_syncs SET state = 'on'")
        .execute(&app.db)
        .await
        .unwrap();
    settle(&app).await;
    let names = ["Just before", "Paused", "Rake", "Together"];
    assert_eq!(other.names(), names);

    // She isn't part of the project anymore.
    let me = anna.ok("GET", "/state", Value::Null).await["user"]["id"].clone();
    let owner = "UPDATE projects SET owner_id = (SELECT id FROM users WHERE email LIKE 'ben%')
        WHERE id = $1";
    sqlx::query(owner)
        .bind(garden)
        .execute(&app.db)
        .await
        .unwrap();
    let path = format!("/projects/{garden}/members/{}", me.as_str().unwrap());
    anna.ok("DELETE", &path, Value::Null).await;
    let new = json!({ "content": "Without her", "project_id": garden });
    ben.ok("POST", "/tasks", new).await;
    settle(&app).await;
    let names = ["Just before", "Paused", "Rake", "Together", "Without her"];
    assert_eq!(other.names(), names);
}

#[tokio::test]
async fn administrators_can_turn_it_off() {
    let (app, server, other) = start(&["Rake"]).await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", json!({})).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    let mut cleo = {
        let invite = anna.ok("POST", "/invites", json!({})).await;
        server.register("cleo", invite["token"].as_str()).await
    };
    for client in [&mut anna, &mut ben] {
        set_up(client, json!({ "projects": ["p"] })).await;
    }
    settle(&app).await;
    ben.ok("PATCH", "/me/sync", json!({ "action": "pause" }))
        .await;
    let notices = async |client: &mut Client<'_>| {
        let found = client.ok("GET", "/notices", Value::Null).await;
        let found = found["items"].as_array().unwrap().clone();
        let found = found.into_iter().filter(|one| one["kind"] == "sync_off");
        found.count()
    };
    let switch = json!({ "account_sync": false });
    anna.ok("PATCH", "/admin/options", switch).await;
    change(&mut anna, "Rake", json!({ "content": "Rake it" })).await;
    settle(&app).await;
    // Once, and only for who uses it.
    assert_eq!(notices(&mut anna).await, 1);
    assert_eq!(notices(&mut ben).await, 0);
    assert_eq!(notices(&mut cleo).await, 0);
    assert_eq!(other.names(), ["Rake"]);
    let status = state_of(&mut anna).await;
    assert_eq!(status["state"], "on");
    let text = status["log"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("An administrator turned off syncing"));
    let token = json!({ "token": "secret" });
    cleo.err("POST", "/me/sync/look", token, 403).await;
    let now = json!({ "action": "now" });
    anna.err("PATCH", "/me/sync", now, 403).await;

    // It goes on with what changed in between.
    let switch = json!({ "account_sync": true });
    anna.ok("PATCH", "/admin/options", switch).await;
    settle(&app).await;
    assert_eq!(other.names(), ["Rake it"]);
    assert_eq!(notices(&mut anna).await, 0);
    // The next time counts again.
    let switch = json!({ "account_sync": false });
    anna.ok("PATCH", "/admin/options", switch).await;
    settle(&app).await;
    assert_eq!(notices(&mut anna).await, 1);
    anna.ok("DELETE", "/me/sync", Value::Null).await;
    assert_eq!(notices(&mut anna).await, 0);
}

/// What both should agree about.
fn compare(here: &[Value], there: &[Value]) {
    let name = |all: &[Value], id: &Value, field: &str| {
        let found = all.iter().find(|one| one["id"] == *id && !id.is_null());
        found.map_or(Value::Null, |one| one[field].clone())
    };
    let ours: BTreeSet<String> = here
        .iter()
        .map(|task| {
            let labels = &task["labels"];
            let parent = name(here, &task["parent_id"], "content");
            json!([
                task["content"],
                task["priority"],
                task["due_date"],
                labels,
                parent
            ])
            .to_string()
        })
        .collect();
    let theirs: BTreeSet<String> = there
        .iter()
        .map(|item| {
            let priority = 5 - item["priority"].as_i64().unwrap();
            let mut labels: Vec<_> = item["labels"].as_array().unwrap().clone();
            labels.sort_by_key(|label| label.to_string());
            let parent = name(there, &item["parent_id"], "content");
            json!([
                item["content"],
                priority,
                item["due"]["date"],
                labels,
                parent
            ])
            .to_string()
        })
        .collect();
    assert_eq!(ours, theirs);
    assert_eq!(here.len(), there.len());
}

/// Show what differs, along with what we know about it.
async fn explain(app: &App, here: &[Value], there: &[Value], other: &Other) {
    let rows: Vec<(String, String, String, Option<String>)> =
        sqlx::query_as("SELECT remote_id, task_id, base, seen FROM sync_tasks")
            .fetch_all(&app.db)
            .await
            .unwrap();
    let mut linked = HashSet::new();
    for one in here {
        let row = rows.iter().find(|row| row.1 == one["id"]);
        let remote = row.map(|row| row.0.as_str()).unwrap_or_default();
        linked.insert(remote.to_owned());
        let theirs = there.iter().find(|item| item["id"] == remote);
        let same = theirs.is_some_and(|theirs| {
            theirs["content"] == one["content"]
                && theirs["due"]["date"] == one["due_date"]
                && theirs["labels"] == one["labels"]
                && theirs["priority"] == 5 - one["priority"].as_i64().unwrap()
                && theirs["parent_id"].is_null() == one["parent_id"].is_null()
        });
        if !same {
            println!("HERE {one}\nROW {row:?}");
            let inner = other.0.lock().unwrap();
            println!("THERE {:?}", inner.get(remote).map(|item| item.to_string()));
            for (kind, args) in &inner.log {
                if args.to_string().contains(&format!("\"{remote}\"")) {
                    println!("  {kind} {args}");
                }
            }
        }
    }
    for item in there
        .iter()
        .filter(|item| !linked.contains(item["id"].as_str().unwrap()))
    {
        let row = rows.iter().find(|row| row.0 == item["id"]);
        println!("ONLY THERE {item}\nROW {row:?}");
    }
}

/// Whatever happens on both sides, they end up the same without anything twice.
#[tokio::test]
async fn both_end_up_the_same() {
    let rounds = std::env::var("SYNC_ROUNDS").map_or(5, |rounds| rounds.parse().unwrap());
    let mut seed = 11u64 + rounds;
    let mut random = move |below: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % below
    };
    for round in 0..rounds {
        let names: Vec<_> = (0..25).map(|i| format!("T{i}")).collect();
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        let (app, server, other) = start(&names).await;
        let mut anna = server.register("anna", None).await;
        set_up(&mut anna, json!({})).await;
        settle(&app).await;
        let project = task(&mut anna, "T0").await["project_id"].clone();
        let mut count = 100;
        for _ in 0..40 {
            for _ in 0..random(4) {
                count += 1;
                let here = tasks(&mut anna).await;
                let there = other.0.lock().unwrap().open();
                if here.is_empty() || there.is_empty() {
                    break;
                }
                let one = here[random(here.len() as u64) as usize].clone();
                let two = there[random(there.len() as u64) as usize].clone();
                let path = format!("/tasks/{}", one["id"].as_str().unwrap());
                let id = two["id"].as_str().unwrap().to_owned();
                let day = format!("2027-02-{:02}", 1 + random(28));
                let label = format!("l{}", random(4));
                match random(16) {
                    0 | 1 => {
                        let new = json!({ "content": format!("H{count}"), "project_id": project });
                        anna.ok("POST", "/tasks", new).await;
                    }
                    2 => {
                        let new = json!({ "content": format!("P{count}"), "parent_id": one["id"] });
                        // It can be too deep.
                        anna.call("POST", &path[..6], new).await;
                    }
                    3 => drop(
                        anna.ok("PATCH", &path, json!({ "content": format!("N{count}") }))
                            .await,
                    ),
                    4 => drop(anna.ok("PATCH", &path, json!({ "due_date": day })).await),
                    5 => drop(anna.ok("PATCH", &path, json!({ "labels": [label] })).await),
                    6 => {
                        let done = json!({ "today": "2027-01-01" });
                        anna.ok("POST", &format!("{path}/complete"), done).await;
                    }
                    7 => drop(anna.ok("PATCH", &path, json!({ "parent_id": null })).await),
                    8 => drop(anna.ok("DELETE", &path, Value::Null).await),
                    9 => {
                        let id = format!("x{count}");
                        let new = item(&id, "p", &format!("X{count}"));
                        other.0.lock().unwrap().put("items", &id, new);
                    }
                    10 => other
                        .0
                        .lock()
                        .unwrap()
                        .set(&id, json!({ "content": format!("M{count}") })),
                    11 => other
                        .0
                        .lock()
                        .unwrap()
                        .set(&id, json!({ "due": { "date": day } })),
                    12 => other
                        .0
                        .lock()
                        .unwrap()
                        .set(&id, json!({ "labels": [label], "priority": 1 + random(4) })),
                    13 => {
                        let command = json!({ "type": "item_complete", "uuid": format!("u{count}"), "args": { "id": id } });
                        other
                            .0
                            .lock()
                            .unwrap()
                            .command(&command, &mut Default::default());
                    }
                    14 => {
                        let command = json!({ "type": "item_delete", "uuid": format!("u{count}"), "args": { "id": id } });
                        other
                            .0
                            .lock()
                            .unwrap()
                            .command(&command, &mut Default::default());
                    }
                    _ => {
                        let command = json!({ "type": "item_move", "uuid": format!("u{count}"), "args": { "id": id, "project_id": "p" } });
                        other
                            .0
                            .lock()
                            .unwrap()
                            .command(&command, &mut Default::default());
                    }
                }
            }
            {
                let mut inner = other.0.lock().unwrap();
                inner.lose_answer = random(6) == 0;
                inner.no_ids = random(8) == 0;
                inner.status = (random(8) == 0).then_some(500);
            }
            for sql in [
                "UPDATE deleted_tasks SET deleted_at = 1",
                "UPDATE sync_queue SET at = 0",
                "UPDATE account_syncs SET next_at = 0",
            ] {
                sqlx::query(sql).execute(&app.db).await.unwrap();
            }
            let is_lost = {
                let inner = other.0.lock().unwrap();
                inner.lose_answer || inner.no_ids
            };
            app.sync_now().await.unwrap();
            if is_lost {
                // Without IDs, they are only recognized by their names. So nobody
                // should change those in between.
                other.with(|inner| {
                    (inner.lose_answer, inner.no_ids, inner.status) = (false, false, None);
                });
                settle(&app).await;
            }
            if state_of(&mut anna).await["state"] == "held" {
                anna.ok("PATCH", "/me/sync", json!({ "action": "confirm" }))
                    .await;
            }
        }
        {
            let mut inner = other.0.lock().unwrap();
            (inner.lose_answer, inner.no_ids, inner.status) = (false, false, None);
        }
        for _ in 0..6 {
            settle(&app).await;
            if state_of(&mut anna).await["state"] == "held" {
                anna.ok("PATCH", "/me/sync", json!({ "action": "confirm" }))
                    .await;
            }
        }
        let status = state_of(&mut anna).await;
        assert_eq!(status["state"], "on", "{round}: {status}");
        assert_eq!(status["problem"], Value::Null, "{round}: {status}");
        let mut there = other.0.lock().unwrap().open();
        let log = status["log"].to_string();
        for line in status["log"].as_array().unwrap() {
            let text = line["text"].as_str().unwrap();
            if text.contains('“') {
                println!("{text}");
            }
        }
        // Deleted there, but it stays here when it has something that wasn't.
        let gone: Vec<String> = sqlx::query_scalar(
            "SELECT task_id FROM sync_tasks
             WHERE base LIKE '%\"gone\":true%' AND remote_id NOT LIKE 'lost:%'",
        )
        .fetch_all(&app.db)
        .await
        .unwrap();
        let all = anna.ok("GET", "/state", Value::Null).await["tasks"].clone();
        let is_gone = |task: &Value| gone.iter().any(|id| task["id"] == id.as_str());
        let mut here = tasks(&mut anna).await;
        for task in here.iter().filter(|task| is_gone(task)) {
            let mut others = all.as_array().unwrap().iter();
            let holds = others.any(|other| other["parent_id"] == task["id"]);
            assert!(
                holds || log.contains("subtasks that are only here"),
                "{task}"
            );
        }
        here.retain(|task| !is_gone(task));
        // Deleted here as a part of something, while someone moved it out of that there.
        let moved: Vec<String> = sqlx::query_scalar(
            "SELECT s.remote_id FROM sync_tasks s WHERE s.task_id NOT IN (SELECT id FROM tasks)
                AND EXISTS (SELECT 1 FROM deleted_tasks d
                WHERE d.id <> s.task_id AND d.data LIKE '%' || s.task_id || '%')",
        )
        .fetch_all(&app.db)
        .await
        .unwrap();
        there.retain(|item| !moved.iter().any(|id| item["id"] == id.as_str()));
        explain(&app, &here, &there, &other).await;
        compare(&here, &there);
        other.log();
        settle(&app).await;
        assert_eq!(other.log(), [""; 0], "it goes on forever");
    }
}

#[tokio::test]
async fn links_people() {
    let (app, server, other) = start(&["Rake", "Water"]).await;
    other.with(|inner| {
        inner.people = [
            json!([{ "id": "me", "full_name": "Anna", "email": "anna@example.net" },
                { "id": "b", "full_name": "Bob", "email": "Bob@example.com" },
                { "id": "c", "full_name": "Carl", "email": "carl@example.net" }]),
            json!([{ "project_id": "p", "user_id": "me", "state": "active" },
                { "project_id": "p", "user_id": "b", "state": "active" },
                { "project_id": "p", "user_id": "c", "state": "deleted", "is_deleted": true }]),
        ];
        inner.set("rake", json!({ "responsible_uid": "b" }));
    });
    let mut anna = server.register("anna", None).await;
    set_up(&mut anna, json!({})).await;
    settle(&app).await;
    let garden = task(&mut anna, "Rake").await["project_id"].clone();
    let invite = anna.ok("POST", "/invites", json!({})).await;
    let mut bob = server.register("bob", invite["token"].as_str()).await;
    let path = format!("/projects/{}/members", garden.as_str().unwrap());
    let join = json!({ "email": "bob@example.com" });
    anna.ok("POST", &path, join).await;
    let people = state_of(&mut anna).await["people"].clone();
    assert_eq!(people.as_array().unwrap().len(), 1, "{people}");
    let bob_id = bob.state().await["user"]["id"].clone();
    assert_eq!(
        (&people[0]["name"], &people[0]["suggested"]),
        (&json!("Bob"), &bob_id)
    );
    // By itself, as it's the same address.
    settle(&app).await;
    assert_eq!(state_of(&mut anna).await["people"][0]["user_id"], bob_id);
    assert_eq!(task(&mut anna, "Rake").await["assignee_id"], bob_id);
    // Not again when that's wrong.
    let nobody = json!({ "id": "b", "user_id": null });
    anna.ok("PUT", "/me/sync/people", nobody).await;
    settle(&app).await;
    assert_eq!(
        state_of(&mut anna).await["people"][0]["user_id"],
        Value::Null
    );
    let link = json!({ "id": "b", "user_id": bob_id });
    anna.ok("PUT", "/me/sync/people", link).await;
    assert_eq!(task(&mut anna, "Rake").await["assignee_id"], bob_id);
    change(&mut anna, "Water", json!({ "assignee_id": bob_id })).await;
    change(&mut anna, "Rake", json!({ "assignee_id": null })).await;
    settle(&app).await;
    assert_eq!(other.named("Water")["responsible_uid"], "b");
    assert_eq!(other.named("Rake")["responsible_uid"], Value::Null);
    // Also for something new.
    let hoe = json!({ "content": "Hoe", "project_id": garden, "assignee_id": bob_id });
    anna.ok("POST", "/tasks", hoe).await;
    settle(&app).await;
    assert_eq!(other.named("Hoe")["responsible_uid"], "b");
    assert_eq!(state_of(&mut anna).await["state"], "on");
}

#[tokio::test]
async fn administrators_can_sync_everyone_now() {
    let (app, server, other) = start(&["Rake"]).await;
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", json!({})).await;
    let mut ben = server.register("ben", invite["token"].as_str()).await;
    async fn run(anna: &mut Client<'_>) -> Value {
        anna.ok("POST", "/admin/jobs/sync", Value::Null).await;
        for _ in 0..400 {
            let shown = anna.ok("GET", "/admin/jobs", Value::Null).await;
            let mut jobs = shown["jobs"].as_array().unwrap().iter();
            let job = jobs.find(|job| job["name"] == "sync").unwrap();
            if job["running"] == false {
                return job["last"].clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("it doesn't finish");
    }
    let last = run(&mut anna).await;
    assert_eq!(last["message"], "Nobody syncs with another app");

    set_up(&mut anna, json!({ "projects": ["p"] })).await;
    settle(&app).await;
    tokio::spawn(app.clone().keep_in_sync());
    // It would wait for long after a problem.
    let later = "UPDATE account_syncs SET next_at = next_at + 86400000, failures = 3";
    sqlx::query(later).execute(&app.db).await.unwrap();
    let id = other.with(|inner| {
        let found = inner
            .things
            .iter()
            .find(|(_, (_, t))| t["content"] == "Rake");
        found.unwrap().0.1.clone()
    });
    other.with(|inner| inner.set(&id, json!({ "content": "Rake it" })));
    let last = run(&mut anna).await;
    assert_eq!(last["message"], "Synced 1 account", "{last}");
    task(&mut anna, "Rake it").await;
    other.with(|inner| inner.status = Some(500));
    let last = run(&mut anna).await;
    assert_eq!(
        last["message"],
        "Synced 1 account, of which 1 had a problem"
    );
    assert_eq!(last["failed"], false);

    ben.err("POST", "/admin/jobs/sync", Value::Null, 403).await;
    let options = json!({ "maintenance": true });
    anna.ok("PATCH", "/admin/options", options).await;
    anna.err("POST", "/admin/jobs/sync", Value::Null, 400).await;
    let options = json!({ "maintenance": false, "account_sync": false });
    anna.ok("PATCH", "/admin/options", options).await;
    anna.err("POST", "/admin/jobs/sync", Value::Null, 400).await;
}

/// Anna and Ben share p there, and each have an account of their own here. Anna
/// syncs it already.
async fn two_accounts<'a>(
    app: &App,
    server: &'a Server,
    other: &Other,
) -> (Client<'a>, Client<'a>) {
    other.with(|inner| {
        inner.people = [
            json!([{ "id": "anna", "full_name": "Anna", "email": "anna@example.com" },
                { "id": "ben", "full_name": "Ben", "email": "ben@example.com" }]),
            json!([{ "project_id": "p", "user_id": "anna", "state": "active" },
                { "project_id": "p", "user_id": "ben", "state": "active" }]),
        ];
    });
    let mut anna = server.register("anna", None).await;
    let invite = anna.ok("POST", "/invites", json!({})).await;
    let ben = server.register("ben", invite["token"].as_str()).await;
    set_up(
        &mut anna,
        json!({ "token": "key-anna", "projects": ["p"], "direction": "here" }),
    )
    .await;
    settle(app).await;
    (anna, ben)
}

async fn projects(client: &mut Client<'_>) -> Vec<Value> {
    let state = client.state().await;
    let all = state["projects"].as_array().unwrap().iter();
    all.filter(|project| project["is_inbox"] == false && project["archived"] == false)
        .cloned()
        .collect()
}

fn ben_syncs() -> Value {
    json!({ "token": "key-ben", "projects": ["p"], "direction": "here" })
}

async fn look(client: &mut Client<'_>) -> Value {
    let found = client
        .ok("POST", "/me/sync/look", json!({ "token": "key-ben" }))
        .await;
    let mut all = found["projects"].as_array().unwrap().iter();
    all.find(|project| project["id"] == "p").unwrap().clone()
}

#[tokio::test]
async fn joins_the_project_of_someone_else() {
    let (app, server, other) = start(&["Rake", "Water"]).await;
    other.with(|inner| inner.set("rake", json!({ "responsible_uid": "ben" })));
    let (mut anna, mut ben) = two_accounts(&app, &server, &other).await;
    let garden = projects(&mut anna).await[0]["id"].clone();
    let found = look(&mut ben).await;
    assert_eq!(
        (&found["shared_by"], &found["joins"]),
        (&json!("anna"), &json!(true))
    );
    set_up(&mut ben, ben_syncs()).await;
    settle(&app).await;
    let all = projects(&mut ben).await;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["id"], garden);
    assert_eq!(tasks(&mut anna).await.len(), 2);
    let notices = anna.ok("GET", "/notices", Value::Null).await;
    assert_eq!(notices["items"][0]["kind"], "joined");
    // They are linked, so this is for the same person here.
    let ben_id = ben.state().await["user"]["id"].clone();
    assert_eq!(state_of(&mut anna).await["people"][0]["user_id"], ben_id);
    assert_eq!(task(&mut anna, "Rake").await["assignee_id"], ben_id);

    // Who was removed doesn't come back like this.
    let path = format!(
        "/projects/{}/members/{}",
        garden.as_str().unwrap(),
        ben_id.as_str().unwrap()
    );
    anna.ok("DELETE", &path, Value::Null).await;
    ben.ok("DELETE", "/me/sync", Value::Null).await;
    assert_eq!(look(&mut ben).await["shared_by"], Value::Null);
    set_up(&mut ben, ben_syncs()).await;
    settle(&app).await;
    assert_ne!(projects(&mut ben).await[0]["id"], garden);
    assert_eq!(ben.state().await["doubles"], json!([]));
}

#[tokio::test]
async fn joins_only_who_is_in_it_there() {
    let (app, server, other) = start(&["Rake"]).await;
    let (mut anna, mut ben) = two_accounts(&app, &server, &other).await;
    sqlx::query("DELETE FROM sync_members")
        .execute(&app.db)
        .await
        .unwrap();
    other.with(|inner| inner.people = Default::default());
    set_up(&mut ben, ben_syncs()).await;
    settle(&app).await;
    let (ours, theirs) = (projects(&mut anna).await, projects(&mut ben).await);
    assert_ne!(ours[0]["id"], theirs[0]["id"]);
    assert_eq!(ben.state().await["doubles"], json!([]));
}

#[tokio::test]
async fn merges_a_project_that_is_here_twice() {
    let (app, server, other) = start(&["Rake", "Water", "Mow"]).await;
    let (mut anna, mut ben) = two_accounts(&app, &server, &other).await;
    let garden = projects(&mut anna).await[0]["id"].clone();
    let garden = garden.as_str().unwrap();
    // This isn't there, so Anna is asked first.
    let secret = json!({ "content": "Secret", "project_id": garden });
    anna.ok("POST", "/tasks", secret).await;
    assert_eq!(look(&mut ben).await["joins"], false);
    set_up(&mut ben, ben_syncs()).await;
    settle(&app).await;
    let own = projects(&mut ben).await[0]["id"].clone();
    assert_ne!(own, garden);
    assert_eq!(ben.state().await["doubles"], json!([]));
    let notices = anna.ok("GET", "/notices", Value::Null).await;
    assert_eq!(notices["items"][0]["kind"], "same");
    assert_eq!(notices["items"][0]["actor"], "ben");

    // Only in the project of Ben, along with what is in both.
    let path = format!("/projects/{}", own.as_str().unwrap());
    let mine = json!({ "own_name": "Yard", "own_color": "red" });
    ben.ok("PATCH", &path, mine).await;
    // He is the only one there, so this is his.
    let look = json!({ "look": { "tint": "blue", "emoji": "🌱" } });
    ben.ok("PUT", &format!("{path}/look"), look).await;
    let path = format!("/projects/{}/sections", own.as_str().unwrap());
    let beds = ben.ok("POST", &path, json!({ "name": "Beds" })).await;
    let dig = json!({ "content": "Dig", "project_id": own, "section_id": beds["id"] });
    let dig = ben.ok("POST", "/tasks", dig).await;
    // Stays away, also when the other has an open section with this name.
    let old = ben.ok("POST", &path, json!({ "name": "Old" })).await;
    let bury = json!({ "content": "Bury", "project_id": own, "section_id": old["id"] });
    ben.ok("POST", "/tasks", bury).await;
    let old = format!("/sections/{}", old["id"].as_str().unwrap());
    ben.ok("PATCH", &old, json!({ "archived": true })).await;
    let theirs = format!("/projects/{garden}/sections");
    anna.ok("POST", &theirs, json!({ "name": "Old" })).await;
    let rake = task(&mut ben, "Rake").await["id"].clone();
    for (name, parent) in [("In dig", &dig["id"]), ("In rake", &rake)] {
        let new = json!({ "content": name, "parent_id": parent, "waits_for": null });
        ben.ok("POST", "/tasks", new).await;
    }
    let link = format!("[Rake](http://here/today?task={})", rake.as_str().unwrap());
    let dig_input = json!({ "waits_for": rake, "description": link });
    change(&mut ben, "Dig", dig_input).await;
    change(&mut ben, "Mow", json!({ "parent_id": dig["id"] })).await;
    let path = format!("/tasks/{}/comments", rake.as_str().unwrap());
    ben.ok("POST", &path, json!({ "content": "With the big one" }))
        .await;
    change(&mut anna, "Water", json!({ "priority": 2 })).await;
    delete(&mut anna, "Mow").await;

    let share = json!({ "email": "ben@example.com" });
    anna.ok("POST", &format!("/projects/{garden}/members"), share)
        .await;
    let doubles = ben.state().await["doubles"].clone();
    assert_eq!(
        doubles,
        json!([{ "project_id": own, "other_id": garden, "name": "Garden", "owner": "anna" }])
    );
    assert_eq!(anna.state().await["doubles"], json!([]));
    let merge = json!({ "project_id": own, "into": garden });
    anna.err("POST", "/me/doubles", merge.clone(), 400).await;
    let expected = json!({ "moved": 4, "same": 2, "left": 1, "comments": 1 });
    let mut preview = merge.clone();
    preview["preview"] = json!(true);
    assert_eq!(ben.ok("POST", "/me/doubles", preview).await, expected);
    assert_eq!(projects(&mut ben).await.len(), 2);
    assert_eq!(ben.ok("POST", "/me/doubles", merge.clone()).await, expected);
    ben.err("POST", "/me/doubles", merge, 400).await;

    for _ in 0..2 {
        let all = projects(&mut ben).await;
        assert_eq!(all.len(), 1);
        assert_eq!(all[0]["id"], garden);
        assert_eq!(all[0]["own_name"], "Yard");
        assert_eq!(all[0]["own_color"], "red");
        assert_eq!(all[0]["look"]["emoji"], "🌱");
        assert_eq!(projects(&mut anna).await[0]["look"], Value::Null);
        assert_eq!(projects(&mut anna).await[0]["name"], "Garden");
        let found = tasks(&mut anna).await;
        let mut names: Vec<_> = found
            .iter()
            .map(|t| t["content"].as_str().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "Bury", "Dig", "In dig", "In rake", "Rake", "Secret", "Water"
            ]
        );
        let rake = task(&mut anna, "Rake").await;
        let dig = task(&mut anna, "Dig").await;
        assert_eq!(dig["waits_for"], rake["id"]);
        let about = dig["description"].as_str().unwrap();
        assert!(about.contains(rake["id"].as_str().unwrap()), "{about}");
        assert_eq!(task(&mut anna, "In dig").await["parent_id"], dig["id"]);
        assert_eq!(task(&mut anna, "In rake").await["parent_id"], rake["id"]);
        assert_eq!(task(&mut anna, "Water").await["priority"], 2);
        let state = anna.state().await;
        let sections = state["sections"].as_array().unwrap();
        let beds = sections.iter().find(|s| s["name"] == "Beds").unwrap();
        assert_eq!(dig["section_id"], beds["id"]);
        let bury = task(&mut anna, "Bury").await["section_id"].clone();
        let old = sections.iter().find(|s| s["id"] == bury).unwrap();
        assert_eq!(
            (&old["name"], &old["archived"]),
            (&json!("Old"), &json!(true))
        );
        let path = format!("/tasks/{}/comments", rake["id"].as_str().unwrap());
        let comments = anna.ok("GET", &path, Value::Null).await;
        assert_eq!(comments[0]["content"], "With the big one");
        assert_eq!(
            state_of(&mut ben).await["projects"][0]["project_id"],
            garden
        );
        // And it stays like that.
        settle(&app).await;
    }
    // What wasn't there anymore can be found back.
    let state = ben.state().await;
    let mut all = state["projects"].as_array().unwrap().iter();
    let old = all.find(|project| project["id"] == own).unwrap();
    assert_eq!(
        (&old["name"], &old["archived"]),
        (&json!("Garden (merged)"), &json!(true))
    );
    assert_eq!(task(&mut ben, "Mow").await["project_id"], own);
    // Both follow what happens there.
    other.with(|inner| {
        inner.put("items", "new", item("new", "p", "New"));
        inner.set("rake", json!({ "content": "Rake it" }));
    });
    settle(&app).await;
    task(&mut ben, "New").await;
    let found = tasks(&mut ben).await;
    let count = |name: &str| found.iter().filter(|t| t["content"] == name).count();
    assert_eq!((count("New"), count("Rake it")), (1, 1));
}

/// Both had it in sync for long before they knew. Who started last is asked.
#[tokio::test]
async fn merges_without_an_invite_and_goes_on_both_ways() {
    let (app, server, other) = start(&["Rake", "Water"]).await;
    let (mut anna, mut ben) = two_accounts(&app, &server, &other).await;
    sqlx::query("UPDATE projects SET archived = 1 WHERE is_inbox = 0")
        .execute(&app.db)
        .await
        .unwrap();
    let both = json!({ "token": "key-ben", "projects": ["p"] });
    set_up(&mut ben, both).await;
    settle(&app).await;
    sqlx::query("UPDATE projects SET archived = 0")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(look(&mut ben).await["twice"], "anna");
    assert_eq!(look(&mut ben).await["shared_by"], Value::Null);
    let garden = projects(&mut anna).await[0]["id"].clone();
    assert_eq!(anna.state().await["doubles"], json!([]));
    let double = ben.state().await["doubles"][0].clone();
    assert_eq!(double["other_id"], garden);
    // Ben can have been removed there since.
    let synced_at: i64 = sqlx::query_scalar("SELECT MAX(synced_at) FROM account_syncs")
        .fetch_one(&app.db)
        .await
        .unwrap();
    let set = "UPDATE account_syncs SET synced_at = $1 WHERE created_at =
        (SELECT MAX(created_at) FROM account_syncs)";
    for (at, count) in [(1, 0), (synced_at, 1)] {
        sqlx::query(set).bind(at).execute(&app.db).await.unwrap();
        let doubles = ben.state().await["doubles"].clone();
        assert_eq!(doubles.as_array().unwrap().len(), count);
    }
    other.log();

    let keep = json!({ "project_id": double["project_id"], "into": garden });
    ben.ok("DELETE", "/me/doubles", keep.clone()).await;
    assert_eq!(ben.state().await["doubles"], json!([]));
    sqlx::query("DELETE FROM kept_projects")
        .execute(&app.db)
        .await
        .unwrap();

    let merged = ben.ok("POST", "/me/doubles", keep).await;
    assert_eq!(
        merged,
        json!({ "moved": 0, "same": 2, "left": 0, "comments": 0 })
    );
    settle(&app).await;
    // That changes nothing there.
    assert_eq!(other.log(), [""; 0]);
    assert_eq!(projects(&mut ben).await.len(), 1);
    change(&mut ben, "Rake", json!({ "content": "Rake it" })).await;
    let new = json!({ "content": "New", "project_id": garden });
    ben.ok("POST", "/tasks", new).await;
    settle(&app).await;
    assert_eq!(other.names(), ["New", "Rake it", "Water"]);
    assert_eq!(tasks(&mut anna).await.len(), 3);
}
