//! Corner cases of how tasks relate to each other, to people and to time.

mod common;

use common::{Client, app_with, id, server};
use serde_json::{Value, json};
use wobbo::App;

async fn user_id(client: &mut Client<'_>) -> String {
    id(&client.state().await["user"])
}

/// A project with everyone in it, made by the first.
async fn shared(owner: &mut Client<'_>, others: &[&str]) -> String {
    let project = owner.project("Home").await;
    let path = format!("/projects/{project}/members");
    for name in others {
        let share = json!({ "email": format!("{name}@example.com") });
        owner.ok("POST", &path, share).await;
    }
    project
}

async fn turns(client: &mut Client<'_>, task: &str) -> Value {
    client.find(task).await.unwrap()["turns"].clone()
}

async fn open_app() -> App {
    app_with(|config| config.open_signup = true).await
}

#[tokio::test]
async fn turns_stay_with_members_when_moving_along() {
    let server = common::server_with(|config| config.open_signup = true).await;
    let mut anna = server.register("anna", None).await;
    let mut ben = server.register("ben", None).await;
    let ids = json!([user_id(&mut anna).await, user_id(&mut ben).await]);
    let home = shared(&mut anna, &["ben"]).await;
    let alone = anna.project("Alone").await;
    let repeats = |parent: Option<&str>| {
        json!({ "content": "Clean", "project_id": home, "parent_id": parent, "due_date": "2027-01-05",
            "recurrence": "FREQ=DAILY", "turns": ids })
    };

    // Below what is moved.
    let parent = anna
        .task(json!({ "content": "House", "project_id": home }))
        .await;
    let child = anna.task(repeats(Some(&parent))).await;
    assert_eq!(turns(&mut anna, &child).await, ids);
    let to = json!({ "project_id": alone });
    anna.ok("PATCH", &format!("/tasks/{parent}"), to).await;
    assert_eq!(turns(&mut anna, &child).await, json!([]));

    // By becoming part of something elsewhere.
    let task = anna.task(repeats(None)).await;
    let to = json!({ "parent_id": parent });
    anna.ok("PATCH", &format!("/tasks/{task}"), to).await;
    assert_eq!(turns(&mut anna, &task).await, json!([]));
}

#[tokio::test]
async fn deleting_an_account_passes_its_turns_on() {
    let server = common::server_with(|config| config.open_signup = true).await;
    let mut anna = server.register("anna", None).await;
    let mut ben = server.register("ben", None).await;
    let mut carl = server.register("carl", None).await;
    let (a, b, c) = (
        user_id(&mut anna).await,
        user_id(&mut ben).await,
        user_id(&mut carl).await,
    );
    let home = shared(&mut anna, &["ben", "carl"]).await;
    let new = json!({ "content": "Clean", "project_id": home, "due_date": "2027-01-05",
        "recurrence": "FREQ=DAILY", "turns": [a, b, c], "assignee_id": b });
    let task = anna.task(new).await;
    let path = format!("/admin/users/{b}");
    anna.ok("PATCH", &path, json!({ "disabled": true })).await;
    anna.ok("DELETE", &path, Value::Null).await;
    let task = anna.find(&task).await.unwrap();
    assert_eq!(task["turns"], json!([a, c]));
    assert_eq!(task["assignee_id"], c);
}

/// What waits is left out along with its subtasks, so waiting for one of those
/// is the same as waiting for the task itself.
#[tokio::test]
async fn nothing_waits_forever_because_of_subtasks() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let top = anna.task(json!({ "content": "Top" })).await;
    let child = anna
        .task(json!({ "content": "Child", "parent_id": top }))
        .await;
    let after = anna
        .task(json!({ "content": "After", "waits_for": child }))
        .await;
    let wait = json!({ "waits_for": after });
    anna.err("PATCH", &format!("/tasks/{top}"), wait.clone(), 400)
        .await;

    // Also when it gets there later.
    let loose = anna.task(json!({ "content": "Loose" })).await;
    let last = anna
        .task(json!({ "content": "Last", "waits_for": loose }))
        .await;
    let wait = json!({ "waits_for": last });
    let goal = anna.task(json!({ "content": "Goal" })).await;
    anna.ok("PATCH", &format!("/tasks/{goal}"), wait).await;
    let into = json!({ "parent_id": goal });
    anna.ok("PATCH", &format!("/tasks/{loose}"), into).await;
    assert_eq!(anna.find(&last).await.unwrap()["waits_for"], Value::Null);
    assert_eq!(anna.find(&goal).await.unwrap()["waits_for"], last);
}

#[tokio::test]
async fn the_last_day_of_the_month_does_not_drift() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    for (rule, dates) in [
        (
            "FREQ=MONTHLY",
            [
                "2027-01-31",
                "2027-02-28",
                "2027-03-31",
                "2027-04-30",
                "2027-05-31",
            ],
        ),
        (
            "FREQ=YEARLY",
            [
                "2024-02-29",
                "2025-02-28",
                "2026-02-28",
                "2027-02-28",
                "2028-02-29",
            ],
        ),
    ] {
        let new = json!({ "content": "Rent", "due_date": dates[0], "recurrence": rule });
        let task = anna.task(new).await;
        for pair in dates.windows(2) {
            let done = json!({ "today": pair[0], "due_date": pair[0] });
            anna.ok("POST", &format!("/tasks/{task}/complete"), done)
                .await;
            assert_eq!(
                anna.find(&task).await.unwrap()["due_date"],
                pair[1],
                "{rule}"
            );
        }
    }
    // Other days have nothing to remember.
    let new = json!({ "content": "Rent", "due_date": "2027-01-28", "recurrence": "FREQ=MONTHLY" });
    let task = anna.task(new).await;
    let done = json!({ "today": "2027-01-28" });
    anna.ok("POST", &format!("/tasks/{task}/complete"), done)
        .await;
    assert_eq!(
        anna.find(&task).await.unwrap()["recurrence"],
        "FREQ=MONTHLY"
    );
}

/// Dates are compared as text.
#[tokio::test]
async fn years_have_four_digits() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    for date in ["+10000-01-01", "-0001-01-01", "+12027-01-05"] {
        let new = json!({ "content": "Far", "due_date": date });
        anna.err("POST", "/tasks", new, 400).await;
    }
    // There is nothing after this, so it's done.
    let new = json!({ "content": "Far", "due_date": "9999-12-31", "recurrence": "FREQ=DAILY" });
    let task = anna.task(new).await;
    let done = json!({ "today": "2027-01-05" });
    anna.ok("POST", &format!("/tasks/{task}/complete"), done)
        .await;
    assert!(anna.find(&task).await.is_none());
}

#[tokio::test]
async fn searching_what_is_done_ignores_case_in_any_language() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let task = anna
        .task(json!({ "content": "Überweisung für Änne" }))
        .await;
    let done = json!({ "today": "2027-01-05" });
    anna.ok("POST", &format!("/tasks/{task}/complete"), done)
        .await;
    for text in [
        "%C3%9Cberweisung",
        "f%C3%BCr",
        "%C3%BCberweisung",
        "%C3%A4nne",
        "FÜR",
    ] {
        let text = text.replace('Ü', "%C3%9C");
        let path = format!("/tasks/completed?search={text}");
        let found = anna.ok("GET", &path, Value::Null).await;
        assert_eq!(found.as_array().unwrap().len(), 1, "{text}");
    }
    // Also without accents, in any order, but only with all of the words.
    for (text, count) in [("uberweisung", 1), ("anne%20fur", 1), ("anne%20tom", 0)] {
        let path = format!("/tasks/completed?search={text}");
        let found = anna.ok("GET", &path, Value::Null).await;
        assert_eq!(found.as_array().unwrap().len(), count, "{text}");
    }
}

#[tokio::test]
async fn jobs_that_were_cut_off_run_again() {
    let app = open_app().await;
    let last = async || -> (i64, Option<i64>) {
        sqlx::query_as("SELECT started_at, finished_at FROM jobs WHERE name = 'clean-up'")
            .fetch_one(&app.db)
            .await
            .unwrap()
    };
    app.run_due_jobs().await.unwrap();
    assert!(last().await.1.is_some());
    // The server stopped halfway, an hour ago.
    sqlx::query("UPDATE jobs SET finished_at = NULL, started_at = started_at - 3600000")
        .execute(&app.db)
        .await
        .unwrap();
    app.run_due_jobs().await.unwrap();
    assert!(last().await.1.is_some());
    // The clock was wrong, and has been set right since.
    sqlx::query("UPDATE jobs SET started_at = started_at + 864000000000")
        .execute(&app.db)
        .await
        .unwrap();
    let ahead = last().await.0;
    app.run_due_jobs().await.unwrap();
    assert!(last().await.0 < ahead);
}

/// Something that was sent late can have added part of it again.
#[tokio::test]
async fn restoring_works_when_part_of_it_is_back_already() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let top = anna.task(json!({ "content": "Top" })).await;
    let new =
        json!({ "id": uuid::Uuid::now_v7().to_string(), "content": "Child", "parent_id": top });
    let child = anna.task(new.clone()).await;
    let comments = format!("/tasks/{child}/comments");
    let comment = json!({ "id": uuid::Uuid::now_v7().to_string(), "content": "Hi" });
    anna.ok("POST", &comments, comment.clone()).await;
    anna.ok("DELETE", &format!("/tasks/{top}"), Value::Null)
        .await;
    let again = json!({ "id": child, "content": "Child" });
    anna.ok("POST", "/tasks", again).await;
    anna.ok("POST", &comments, comment).await;
    anna.ok("POST", &format!("/tasks/{top}/restore"), Value::Null)
        .await;
    assert!(anna.find(&top).await.is_some());
    let comments = anna.ok("GET", &comments, Value::Null).await;
    assert_eq!(comments.as_array().unwrap().len(), 1);
}
