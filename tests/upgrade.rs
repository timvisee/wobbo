//! Upgrading a database of an earlier version that is in use.

mod common;

use common::{Server, app_with, id};
use serde_json::{Value, json};
use sqlx::{AnyPool, any::AnyPoolOptions, migrate::Migrator};
use wobbo::db::MIGRATOR;

/// The last migration of the version to upgrade from.
const BEFORE: i64 = 21;

async fn open(url: &str) -> AnyPool {
    sqlx::any::install_default_drivers();
    let one = AnyPoolOptions::new().max_connections(1);
    one.connect(url).await.unwrap()
}

/// Everything that refers to something else is in here once.
async fn fill(url: &str) {
    let db = open(url).await;
    let old = MIGRATOR.iter().filter(|one| one.version <= BEFORE).cloned();
    let old = Migrator::with_migrations(old.collect());
    old.run(&db).await.unwrap();
    for sql in [
        "INSERT INTO users (id, email, name, is_admin, disabled, created_at)
         VALUES ('u', 'anna@example.com', 'Anna', 1, 0, 5)",
        "INSERT INTO projects (id, owner_id, name, color, is_inbox, archived, created_at)
         VALUES ('p', 'u', 'Inbox', 'gray', 1, 0, 5)",
        "INSERT INTO project_members (project_id, user_id, position, favorite, layout)
         VALUES ('p', 'u', 0, 0, 'list')",
        "INSERT INTO tasks (id, project_id, content, description, priority, due_date, due_time,
            recurrence, position, created_at)
         VALUES ('t', 'p', 'Plants', '', 4, '2026-01-05', '09:00', 'FREQ=DAILY', 1, 5)",
        "INSERT INTO task_labels (task_id, name) VALUES ('t', 'home')",
        "INSERT INTO comments (id, task_id, user_id, content, created_at)
         VALUES ('c', 't', 'u', 'Hi', 5)",
        "INSERT INTO completions (id, user_id, task_id, project_id, due_date, completed_at)
         VALUES ('d', 'u', 't', 'p', '2026-01-04', 6)",
        "INSERT INTO activity (id, project_id, task_id, user_id, at, kind, content, changes, quiet)
         VALUES ('a', 'p', 't', 'u', 5, 'added', 'Plants', '{}', 0)",
    ] {
        sqlx::query(sql).execute(&db).await.unwrap();
    }
    db.close().await;
}

#[tokio::test]
async fn everything_is_still_there() {
    let path = std::env::temp_dir().join(format!("wobbo-test-{}.db", uuid::Uuid::new_v4()));
    let app = app_with(|config| {
        if config.database_url.starts_with("sqlite:") {
            config.database_url = format!("sqlite://{}?mode=rwc", path.display());
        }
        let url = config.database_url.clone();
        // This can't wait for anything by itself.
        let filled = std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().unwrap();
            runtime.block_on(fill(&url));
        });
        filled.join().unwrap();
    })
    .await;
    let link = app.password_reset_link("anna@example.com").await.unwrap();
    let server = Server(app.router());
    let mut anna = server.client();
    let token = link.rsplit('/').next().unwrap();
    let body = json!({ "token": token, "password": "a new password" });
    anna.ok("POST", "/auth/reset", body).await;

    let task = anna.find("t").await.unwrap();
    assert_eq!(task["labels"], json!(["home"]));
    assert_eq!(
        (&task["comment_count"], &task["last_done_at"]),
        (&json!(1), &json!(6))
    );
    let activity = anna.ok("GET", "/activity", Value::Null).await;
    assert_eq!(activity["items"][0]["id"], "a");
    // Changes are noticed as well.
    let done = json!({ "today": "2026-01-05", "due_date": "2026-01-05" });
    anna.ok("POST", "/tasks/t/complete", done).await;
    assert_eq!(anna.find("t").await.unwrap()["due_date"], "2026-01-06");
    let activity = anna.ok("GET", "/tasks/t/activity", Value::Null).await;
    assert_eq!(activity["items"].as_array().unwrap().len(), 2);
    let new = anna.ok("POST", "/tasks", json!({ "content": "New" })).await;
    assert!(anna.find(&id(&new)).await.is_some());
    std::fs::remove_file(path).ok();
}
