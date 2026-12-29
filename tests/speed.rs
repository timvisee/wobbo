//! How long things take with a lot of tasks. Takes a while and depends on the
//! machine, so it only prints numbers and has to be asked for:
//!
//! cargo test --release --test speed -- --ignored --nocapture

mod common;

use std::time::Instant;

use common::{Client, Server, app_with};
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;

const TASKS: usize = 20_000;
const PROJECTS: usize = 10;
const PEOPLE: usize = 5;
const DAY: i64 = 86_400_000;

fn id(kind: usize, n: usize) -> String {
    format!("{kind:08x}-0000-7000-8000-{n:012x}")
}

/// Do something a few times, and print the median.
async fn measure(client: &mut Client<'_>, what: &str, requests: &[(&str, String, Value)]) {
    let mut times = vec![];
    for (method, path, body) in requests {
        let start = Instant::now();
        let (status, answer) = client.call(method, path, body.clone()).await;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        assert!(status.is_success(), "{method} {path}: {status} {answer}");
    }
    times.sort_by(f64::total_cmp);
    println!("{what:<34} {:>8.1} ms", times[times.len() / 2]);
}

/// Run one statement many times.
async fn fill(tx: &mut sqlx::AnyConnection, table: &str, rows: impl Iterator<Item = String>) {
    let rows: Vec<_> = rows.collect();
    for rows in rows.chunks(500) {
        let sql = format!("INSERT INTO {table} VALUES {}", rows.join(", "));
        sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(&mut *tx)
            .await
            .unwrap();
        // Not a change that anyone has to hear about.
        sqlx::raw_sql("DELETE FROM task_changes")
            .execute(&mut *tx)
            .await
            .unwrap();
    }
}

#[tokio::test]
#[ignore = "takes long"]
async fn with_many_tasks() {
    let app = app_with(|config| config.open_signup = true).await;
    let db = app.db.clone();
    let server = Server(app.router());
    let mut anna = server.register("anna", None).await;
    let mut projects = vec![];
    for n in 0..PROJECTS {
        projects.push(anna.project(&format!("Project {n}")).await);
    }
    for n in 1..PEOPLE {
        server.register(&format!("person{n}"), None).await;
        for project in &projects {
            let share = json!({ "email": format!("person{n}@example.com") });
            anna.ok("POST", &format!("/projects/{project}/members"), share)
                .await;
        }
    }
    let people: Vec<String> = sqlx::query_scalar("SELECT id FROM users ORDER BY id")
        .fetch_all(&db)
        .await
        .unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    let mut tx = db.begin().await.unwrap();
    // One in five is a subtask, and one in four is done.
    let done = |n: usize| n % 20 >= 15;
    let project = |n: usize| &projects[(n / 20) % PROJECTS];
    let tasks = (0..TASKS).map(|n| {
        let parent = if n % 5 == 4 { format!("'{}'", id(1, n - 1)) } else { "NULL".into() };
        let at = now - (n as i64 % 300) * DAY;
        let done = if done(n) { at.to_string() } else { "NULL".into() };
        format!(
            "('{}', '{}', {parent}, 'Task number {n}', 'Some words', 4, '2027-01-{:02}', '{}', {n}, {done}, {at})",
            id(1, n), project(n), n % 28 + 1, people[n % PEOPLE],
        )
    });
    fill(&mut tx, "tasks (id, project_id, parent_id, content, description, priority, due_date, created_by, position, completed_at, created_at)", tasks).await;
    let labels = (0..TASKS / 2).map(|n| format!("('{}', 'label{}')", id(1, n * 2), n % 30));
    fill(&mut tx, "task_labels (task_id, name)", labels).await;
    let comments = (0..TASKS / 4).map(|n| {
        format!(
            "('{}', '{}', '{}', 'A comment', {now})",
            id(2, n),
            id(1, n * 4),
            people[n % PEOPLE]
        )
    });
    fill(
        &mut tx,
        "comments (id, task_id, user_id, content, created_at)",
        comments,
    )
    .await;
    let completions = (0..TASKS * 2).map(|n| {
        let (task, at) = (n % TASKS, now - (n as i64 % 500) * DAY);
        format!(
            "('{}', '{}', '{}', '{}', {at})",
            id(3, n),
            people[n % PEOPLE],
            id(1, task),
            project(task)
        )
    });
    fill(
        &mut tx,
        "completions (id, user_id, task_id, project_id, completed_at)",
        completions,
    )
    .await;
    let activity = (0..TASKS * 5).map(|n| {
        let (task, at) = (n % TASKS, now - (n as i64 % 1000) * DAY / 4);
        format!(
            "('{}', '{}', '{}', '{}', {at}, 'changed', 'Task', '{{}}', {})",
            id(4, n),
            project(task),
            id(1, task),
            people[n % PEOPLE],
            (n % 5 == 0) as i64
        )
    });
    fill(
        &mut tx,
        "activity (id, project_id, task_id, user_id, at, kind, content, changes, quiet)",
        activity,
    )
    .await;
    tx.commit().await.unwrap();
    if std::env::var("TEST_ANALYZE").is_ok() {
        sqlx::raw_sql("ANALYZE").execute(&db).await.unwrap();
    }

    let get = |path: &str| vec![("GET", path.to_owned(), Value::Null); 5];
    println!();
    measure(&mut anna, "state", &get("/state")).await;
    measure(
        &mut anna,
        "one task",
        &get(&format!("/tasks/{}", id(1, 40))),
    )
    .await;
    let each = |make: &dyn Fn(usize) -> (&'static str, String, Value)| {
        (0..9).map(make).collect::<Vec<_>>()
    };
    let complete = |n: usize| {
        (
            "POST",
            format!("/tasks/{}/complete", id(1, n * 20)),
            json!({ "today": "2027-01-01" }),
        )
    };
    measure(&mut anna, "complete", &each(&complete)).await;
    let reopen = |n: usize| {
        (
            "POST",
            format!("/tasks/{}/reopen", id(1, n * 20)),
            Value::Null,
        )
    };
    measure(&mut anna, "reopen", &each(&reopen)).await;
    let edit = |n: usize| {
        (
            "PATCH",
            format!("/tasks/{}", id(1, n * 20)),
            json!({ "content": "New name" }),
        )
    };
    measure(&mut anna, "edit", &each(&edit)).await;
    let add = |_| {
        (
            "POST",
            "/tasks".to_owned(),
            json!({ "content": "New", "project_id": projects[0] }),
        )
    };
    measure(&mut anna, "add", &each(&add)).await;
    // The open tasks of one project, with the last one moved to the top.
    let ids: Vec<_> = (0..TASKS)
        .filter(|n| project(*n) == &projects[0] && !done(*n))
        .map(|n| id(1, n))
        .collect();
    let few = |n: usize| {
        let mut ids = ids[..20].to_vec();
        ids.rotate_right(n % 19 + 1);
        ("POST", "/tasks/reorder".to_owned(), json!({ "ids": ids }))
    };
    measure(&mut anna, "reorder 20 tasks", &each(&few)).await;
    let many = |n: usize| {
        let mut ids = ids.clone();
        ids.rotate_right(n + 1);
        ("POST", "/tasks/reorder".to_owned(), json!({ "ids": ids }))
    };
    measure(
        &mut anna,
        &format!("reorder {} tasks", ids.len()),
        &each(&many)[..3],
    )
    .await;
    measure(&mut anna, "activity", &get("/activity")).await;
    measure(
        &mut anna,
        "activity of a project",
        &get(&format!("/activity?project_id={}", projects[1])),
    )
    .await;
    measure(
        &mut anna,
        "activity of a person",
        &get(&format!("/activity?user_id={}", people[1])),
    )
    .await;
    measure(
        &mut anna,
        "activity of a task",
        &get(&format!("/tasks/{}/activity", id(1, 40))),
    )
    .await;
    measure(&mut anna, "statistics", &get("/stats")).await;
    measure(&mut anna, "completed tasks", &get("/tasks/completed")).await;
    measure(
        &mut anna,
        "search in completed tasks",
        &get("/tasks/completed?search=number%2019"),
    )
    .await;
    measure(&mut anna, "comments", &get("/comments")).await;
    let delete = |n: usize| {
        (
            "DELETE",
            format!("/tasks/{}", id(1, 200 + n * 20)),
            Value::Null,
        )
    };
    measure(&mut anna, "delete", &each(&delete)).await;
    measure(&mut anna, "trash", &get("/trash")).await;
    measure(
        &mut anna,
        "delete a project",
        &[("DELETE", format!("/projects/{}", projects[9]), Value::Null)],
    )
    .await;
}
