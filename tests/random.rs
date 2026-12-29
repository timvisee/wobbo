//! Several people do a lot of random things, sometimes at once and sometimes
//! twice. Whatever happens, what is stored has to keep making sense.
//!
//! To look for more: TEST_SEED=7 TEST_STEPS=5000 cargo test --test random

mod common;

use std::collections::{HashMap, HashSet};

use common::{Client, Server, app_with, id};
use futures_util::future::join_all;
use serde_json::{Value, json};
use sqlx::AnyPool;

const NAMES: [&str; 4] = ["anna", "ben", "carl", "dora"];
const DATES: [&str; 6] = [
    "2027-01-05",
    "2027-01-31",
    "2028-02-29",
    "2026-12-01",
    "2027-06-30",
    "9999-12-30",
];
const RULES: [&str; 7] = [
    "FREQ=DAILY",
    "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH",
    "FREQ=MONTHLY",
    "FREQ=MONTHLY;BYMONTHDAY=-1",
    "FREQ=YEARLY;FROM=DONE",
    "FREQ=WEEKLY;FLEX=1",
    "FREQ=YEARLY;INTERVAL=100",
];

/// Random enough, and the same every time.
struct Random(u64);

impl Random {
    fn below(&mut self, max: usize) -> usize {
        // Xorshift.
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % max
    }

    fn one_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> Option<&'a T> {
        (!items.is_empty()).then(|| &items[self.below(items.len())])
    }

    /// The ID of one of these, or none now and then.
    fn id(&mut self, items: &Value) -> Value {
        let items = items.as_array().map_or(&[][..], |items| items);
        match self.pick(items) {
            Some(item) if !self.one_in(4) => item["id"].clone(),
            _ => Value::Null,
        }
    }
}

type Step = (&'static str, String, Value);

/// Some fields of a task, most of them valid.
fn fields(random: &mut Random, state: &Value) -> Value {
    let mut input = json!({});
    let project = random.pick(state["projects"].as_array().unwrap()).unwrap();
    let project = project["id"].as_str().unwrap();
    let members = &state["members"][project];
    for _ in 0..random.below(5) {
        match random.below(12) {
            0 => input["project_id"] = json!(project),
            1 | 2 => input["parent_id"] = random.id(&state["tasks"]),
            3 => input["section_id"] = random.id(&state["sections"]),
            4 => input["assignee_id"] = random.id(members),
            5 | 6 => {
                let people = members.as_array().unwrap();
                let mut ids: Vec<_> = people.iter().map(id).collect();
                ids.truncate(random.below(4));
                input["turns"] = json!(ids);
                input["due_date"] = json!(random.pick(&DATES));
                input["recurrence"] = json!(random.pick(&RULES));
            }
            7 | 8 => input["waits_for"] = random.id(&state["tasks"]),
            9 => input["due_date"] = json!(random.pick(&DATES)),
            10 => input["wait_until"] = json!(random.pick(&DATES)),
            _ => input["labels"] = json!(["a", format!("b{}", random.below(3))]),
        }
    }
    input
}

/// Something that a person could do now.
fn step(random: &mut Random, state: &Value, seen: &mut Vec<String>) -> Step {
    let tasks = state["tasks"].as_array().unwrap();
    // Sometimes one that is done, deleted, or that someone else has.
    let task = match random.pick(tasks) {
        Some(task) if !random.one_in(6) => task.clone(),
        _ => json!({ "id": random.pick(seen).cloned().unwrap_or_default() }),
    };
    let path = format!("/tasks/{}", task["id"].as_str().unwrap());
    let project = random.pick(state["projects"].as_array().unwrap()).unwrap();
    let project_id = project["id"].as_str().unwrap();
    match random.below(40) {
        0..8 => {
            let mut input = fields(random, state);
            let id = uuid::Uuid::new_v4().to_string();
            input["id"] = json!(id);
            input["content"] = json!("Something");
            seen.push(id);
            ("POST", "/tasks".into(), input)
        }
        8..16 => ("PATCH", path, fields(random, state)),
        16..22 => {
            let due = match random.one_in(5) {
                true => json!(random.pick(&DATES)),
                false => task["due_date"].clone(),
            };
            let again = random.one_in(8);
            let today = random.pick(&DATES);
            let input = json!({ "today": today, "due_date": due, "again": again });
            ("POST", format!("{path}/complete"), input)
        }
        22 | 23 => ("POST", format!("{path}/reopen"), Value::Null),
        24 => {
            let date = random.pick(&DATES).unwrap();
            let details = json!({ "wait_until": random.pick(&DATES), "assignee_id": random.id(&state["members"][project_id]) });
            ("POST", format!("{path}/reopen?due_date={date}"), details)
        }
        25 | 26 => ("DELETE", path, Value::Null),
        27..30 => {
            let id = random.pick(seen).cloned().unwrap_or_default();
            ("POST", format!("/tasks/{id}/restore"), Value::Null)
        }
        30..33 => {
            let mut ids: Vec<_> = tasks.iter().map(id).collect();
            ids.truncate(random.below(12));
            ids.extend(random.pick(seen).cloned());
            ids.push(id(&task));
            ids.rotate_right(1);
            let target = random.one_in(2).then(
                || json!({ "task_id": task["id"], "project_id": project_id, "section_id": null }),
            );
            let order = json!({ "ids": ids, "target": target });
            ("POST", "/tasks/reorder".into(), order)
        }
        33 => {
            let input = json!({ "content": "Hello" });
            ("POST", format!("{path}/comments"), input)
        }
        34 => {
            let path = format!("/projects/{project_id}/sections");
            ("POST", path, json!({ "name": "Section" }))
        }
        35 => match state["sections"]
            .as_array()
            .and_then(|all| random.pick(all))
        {
            Some(section) => ("DELETE", format!("/sections/{}", id(section)), Value::Null),
            None => ("DELETE", "/sections/none".into(), Value::Null),
        },
        36 if random.one_in(3) => ("DELETE", format!("/projects/{project_id}"), Value::Null),
        36 => {
            let new = json!({ "name": "New", "color": "teal", "layout": "list" });
            ("POST", "/projects".into(), new)
        }
        37 | 38 => {
            let name = random.pick(&NAMES).unwrap();
            let share = json!({ "email": format!("{name}@example.com") });
            ("POST", format!("/projects/{project_id}/members"), share)
        }
        _ => {
            let members = state["members"][project_id].as_array().unwrap();
            let member = id(random.pick(members).unwrap());
            let path = format!("/projects/{project_id}/members/{member}");
            ("DELETE", path, Value::Null)
        }
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: String,
    project_id: String,
    section_id: Option<String>,
    parent_id: Option<String>,
    assignee_id: Option<String>,
    waits_for: Option<String>,
    turns: Option<String>,
    due_date: Option<String>,
    recurrence: Option<String>,
    completed_at: Option<i64>,
    position: i64,
}

/// Check everything that has to be true at any time.
async fn check(db: &AnyPool) {
    let mut tx = db.begin().await.unwrap();
    let rows: Vec<Row> = sqlx::query_as("SELECT * FROM tasks")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
    let pairs =
        async |tx: &mut sqlx::AnyConnection, sql: &'static str| -> HashSet<(String, String)> {
            let rows = sqlx::query_as(sql).fetch_all(tx).await.unwrap();
            rows.into_iter().collect()
        };
    let members = pairs(&mut tx, "SELECT project_id, user_id FROM project_members").await;
    let sections = pairs(&mut tx, "SELECT project_id, id FROM sections").await;
    let trash = pairs(&mut tx, "SELECT id, project_id FROM deleted_tasks").await;
    let owners = pairs(&mut tx, "SELECT id, owner_id FROM projects").await;
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task_changes")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(left, 0, "changes that nobody looked at");
    for owner in &owners {
        assert!(members.contains(owner), "an owner has no access");
    }

    let tasks: HashMap<&str, &Row> = rows.iter().map(|row| (row.id.as_str(), row)).collect();
    for (id, _) in &trash {
        assert!(!tasks.contains_key(id.as_str()), "{id} is in the trash too");
    }
    for task in &rows {
        let name = &task.id;
        let of_project = |id: &String| (task.project_id.clone(), id.clone());
        assert!(task.position >= 0, "position of {name}");
        if let Some(id) = &task.assignee_id {
            assert!(members.contains(&of_project(id)), "assignee of {name}");
        }
        if let Some(id) = &task.section_id {
            assert!(sections.contains(&of_project(id)), "section of {name}");
        }
        if let Some(text) = &task.turns {
            let ids: Vec<String> = serde_json::from_str(text).unwrap();
            assert!(ids.len() > 1, "{name} takes turns alone");
            let known = ids.iter().all(|id| members.contains(&of_project(id)));
            assert!(known, "turns of {name}");
        }
        assert!(task.recurrence.is_none() || task.due_date.is_some());
        assert!(task.due_date.as_ref().is_none_or(|date| date.len() == 10));
        if let Some(id) = &task.parent_id {
            let parent = tasks[id.as_str()];
            assert_eq!(parent.project_id, task.project_id, "project of {name}");
            assert_eq!(parent.section_id, task.section_id, "section of {name}");
            let hidden = parent.completed_at.is_some() && task.completed_at.is_none();
            assert!(!hidden, "{name} is open below something that is done");
        }
        let mut level = 0;
        let mut up = Some(*tasks.get(name.as_str()).unwrap());
        while let Some(task) = up {
            level += 1;
            assert!(level <= 6, "{name} is too deep or in a circle");
            up = task.parent_id.as_ref().map(|id| tasks[id.as_str()]);
        }
        // Whatever has to happen before this task shows up again.
        if let Some(id) = &task.waits_for {
            let other = tasks[id.as_str()];
            assert_eq!(other.project_id, task.project_id, "{name} waits elsewhere");
            let mut before = vec![other];
            let mut known = HashSet::new();
            while let Some(other) = before.pop() {
                assert_ne!(other.id, *name, "a task waits for itself");
                if known.insert(&other.id) {
                    let next = [&other.waits_for, &other.parent_id];
                    before.extend(next.into_iter().flatten().map(|id| tasks[id.as_str()]));
                }
            }
        }
    }
}

fn setting(name: &str, default: u64) -> u64 {
    let value = std::env::var(name).ok();
    value.map_or(default, |value| value.parse().unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn stays_consistent() {
    let mut random = Random(setting("TEST_SEED", 20270105).max(1));
    let steps = setting("TEST_STEPS", 160);
    let app = app_with(|config| config.open_signup = true).await;
    let db = app.db.clone();
    let server = Server(app.router());
    let mut people = vec![];
    for name in NAMES {
        people.push(server.register(name, None).await);
    }
    let home = people[0].project("Home").await;
    for name in &NAMES[1..] {
        let share = json!({ "email": format!("{name}@example.com") });
        let path = format!("/projects/{home}/members");
        people[0].ok("POST", &path, share).await;
    }

    let mut seen = vec![];
    let mut recent: Vec<Step> = vec![];
    let (mut done, mut refused) = (0, 0);
    for round in 0..steps / 4 {
        // Half way, someone is gone.
        if round == steps / 8 {
            let state = people.pop().unwrap().state().await;
            let path = format!("/admin/users/{}", id(&state["user"]));
            people[0]
                .ok("PATCH", &path, json!({ "disabled": true }))
                .await;
            people[0].ok("DELETE", &path, Value::Null).await;
            check(&db).await;
        }
        let who = random.below(people.len());
        let state = people[who].state().await;
        // What someone sees is complete.
        let shown = state["tasks"].as_array().unwrap();
        let ids: HashSet<_> = shown.iter().map(|task| &task["id"]).collect();
        for task in shown {
            let parent = &task["parent_id"];
            assert!(parent.is_null() || ids.contains(parent));
        }
        let mut now: Vec<_> = (0..4)
            .map(|_| step(&mut random, &state, &mut seen))
            .collect();
        // A request that was sent before, maybe by someone else.
        now.extend(random.pick(&recent).cloned());
        let send = |step: Step| {
            let person = &people[who];
            let mut tab = Client {
                server: person.server,
                cookie: person.cookie.clone(),
                user: None,
            };
            async move {
                let (method, path, body) = step;
                let (status, answer) = tab.call(method, &path, body.clone()).await;
                let known = [400, 403, 404, 409].contains(&status.as_u16());
                assert!(
                    status.is_success() || known,
                    "{method} {path} {body}: {status} {answer}"
                );
                status.is_success()
            }
        };
        let results = if random.one_in(2) {
            join_all(now.iter().cloned().map(send)).await
        } else {
            let mut results = vec![];
            for step in now.iter().cloned() {
                results.push(send(step).await);
            }
            results
        };
        done += results.iter().filter(|ok| **ok).count();
        refused += results.iter().filter(|ok| !**ok).count();
        recent = now;
        check(&db).await;
    }
    // Or this doesn't test anything.
    assert!(done * 2 > refused, "{done} went well, {refused} did not");
}
