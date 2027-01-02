//! What administrators can see and change about the server.

mod common;

use common::*;
use serde_json::{Value, json};
use wobbo::{App, db::now};

const NONE: Value = Value::Null;

/// An administrator, and someone else.
async fn two(server: &Server) -> (Client<'_>, Client<'_>) {
    let mut anna = server.register("anna", None).await;
    let invite = token(&anna.ok("POST", "/invites", NONE).await);
    let ben = server.register("ben", Some(&invite)).await;
    (anna, ben)
}

async fn user_id(client: &mut Client<'_>) -> String {
    client.state().await["user"]["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
async fn only_for_administrators() {
    let server = server().await;
    let (_, mut ben) = two(&server).await;
    for (method, path) in [
        ("GET", "/admin/users"),
        ("GET", "/admin/users/x"),
        ("GET", "/admin/log.csv"),
        ("GET", "/admin/statistics?today=0"),
        ("GET", "/admin/activity"),
        ("GET", "/admin/options"),
        ("GET", "/admin/log"),
        ("GET", "/admin/jobs"),
        ("POST", "/admin/jobs/clean-up"),
        ("POST", "/admin/sign-out"),
        ("GET", "/admin/backups/backup-20260101-000000.db"),
        ("GET", "/admin/backups/backup-20260101-000000.db/restore"),
        ("POST", "/admin/backups/backup-20260101-000000.db/restore"),
        ("DELETE", "/admin/users/x"),
        ("POST", "/admin/users/x/sign-out"),
    ] {
        ben.err(method, path, NONE, 403).await;
        server.client().err(method, path, NONE, 401).await;
    }
    let input = json!({ "open_signup": true });
    ben.err("PATCH", "/admin/options", input, 403).await;
}

#[tokio::test]
async fn options_change_right_away_and_stay() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let (mut anna, mut ben) = two(&server).await;
    server
        .client()
        .err("POST", "/auth/register", registration("cas", None), 403)
        .await;
    let input = json!({ "open_signup": true, "name": " Home ", "announcement": "Hi", "sign_in_text": "Ask Anna", "accent": "blue", "keep_deleted_days": 7 });
    let shown = anna.ok("PATCH", "/admin/options", input).await;
    assert_eq!(shown["options"]["name"], "Home");
    assert_eq!(shown["defaults"]["name"], "Wobbo");
    assert_eq!(shown["changed"].as_array().unwrap().len(), 6);
    server.register("cas", None).await;
    let state = ben.state().await;
    let shown = server.client().ok("GET", "/auth", NONE).await;
    assert_eq!(shown["text"], "Ask Anna");
    assert_eq!(state["server"]["announcement"], "Hi");
    assert_eq!(state["server"]["accent"], "blue");
    assert_eq!(state["server"]["keep_deleted_days"], 7);
    let info = server.client().ok("GET", "/auth", NONE).await;
    assert_eq!(
        (&info["name"], &info["open_signup"]),
        (&json!("Home"), &json!(true))
    );
    // Not about the user, so not part of the export.
    assert!(ben.ok("GET", "/export", NONE).await["server"].is_null());

    // A way back to another website.
    let back = json!({ "back_url": "https://example.com/apps", "back_text": "Our apps" });
    anna.ok("PATCH", "/admin/options", back.clone()).await;
    let info = server.client().ok("GET", "/auth", NONE).await;
    assert_eq!(info["back_url"], back["back_url"]);
    assert_eq!(info["back_text"], back["back_text"]);
    let none = json!({ "back_url": null, "back_text": null });
    anna.ok("PATCH", "/admin/options", none).await;

    // All or nothing.
    for bad in [
        json!({ "back_url": "example.com" }),
        json!({ "back_url": "javascript:alert(1)" }),
        json!({ "back_text": "x".repeat(41) }),
        json!({ "name": "" }),
        json!({ "name": "Fine", "session_days": 0 }),
        json!({ "session_days": "many" }),
        json!({ "theme": "pink" }),
        json!({ "webhooks": "maybe" }),
        json!({ "secret": 1 }),
        json!({ "announcement": "x".repeat(501) }),
    ] {
        anna.err("PATCH", "/admin/options", bad, 400).await;
    }
    let shown = anna.ok("GET", "/admin/options", NONE).await;
    assert_eq!(shown["options"]["name"], "Home");

    // Back to what the configuration says.
    let input = json!({ "open_signup": null, "name": null });
    let shown = anna.ok("PATCH", "/admin/options", input).await;
    assert_eq!(shown["options"]["open_signup"], false);
    assert_eq!(shown["changed"].as_array().unwrap().len(), 4);
    let log = anna.ok("GET", "/admin/log", NONE).await["entries"].clone();
    let actions: Vec<_> = log
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["action"].as_str().unwrap())
        .collect();
    assert!(actions.contains(&"Changed name to “Home”"), "{actions:?}");
    assert!(
        actions.contains(&"Changed open signup from true to false"),
        "{actions:?}"
    );
    assert_eq!(log[0]["user_name"], "anna");
}

#[tokio::test]
async fn maintenance_keeps_everyone_else_out() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let (mut anna, mut ben) = two(&server).await;
    let project = ben.project("Garden").await;
    let link = ben
        .ok(
            "POST",
            &format!("/projects/{project}/links"),
            json!({ "name": "All", "view": true }),
        )
        .await;
    let link = format!("/shared/{}", token(&link));
    server.client().ok("GET", &link, NONE).await;

    let input = json!({ "maintenance": true, "maintenance_message": "Back at noon" });
    anna.ok("PATCH", "/admin/options", input).await;
    let (status, answer) = ben.call("GET", "/state", NONE).await;
    assert_eq!(
        (status.as_u16(), &answer["error"]),
        (503, &json!("Back at noon"))
    );
    ben.err("POST", "/tasks", json!({ "content": "Later" }), 503)
        .await;
    ben.err("GET", "/admin/users", NONE, 403).await;
    server.client().err("GET", &link, NONE, 503).await;
    let (status, answer) = server.client().call("GET", "/v1/tasks", NONE).await;
    assert_eq!(
        (status.as_u16(), &answer["error"]["code"]),
        (503, &json!("unavailable"))
    );
    server.client().ok("GET", "/v1/openapi.json", NONE).await;
    let info = server.client().ok("GET", "/auth", NONE).await;
    assert_eq!(info["maintenance"], "Back at noon");

    // Administrators can look, and use their own pages.
    anna.state().await;
    anna.err("POST", "/tasks", json!({ "content": "Later" }), 503)
        .await;
    anna.ok("GET", "/admin/users", NONE).await;
    // Only they can sign in.
    let sign_in =
        |name: &str| json!({ "email": format!("{name}@example.com"), "password": "correct horse" });
    server
        .client()
        .err("POST", "/auth/login", sign_in("ben"), 503)
        .await;
    server
        .client()
        .err(
            "POST",
            "/auth/login",
            json!({ "email": "ben@example.com", "password": "wrong" }),
            401,
        )
        .await;
    let mut again = server.client();
    again.ok("POST", "/auth/login", sign_in("anna")).await;
    again
        .ok("PATCH", "/admin/options", json!({ "maintenance": false }))
        .await;
    ben.task(json!({ "content": "Now" })).await;
    server.client().ok("GET", &link, NONE).await;

    // From the command line, which is another process.
    app.set_maintenance(true, "").await.unwrap();
    ben.err("GET", "/state", NONE, 503).await;
    app.set_maintenance(false, "").await.unwrap();
    ben.state().await;
    let log = anna.ok("GET", "/admin/log", NONE).await["entries"].clone();
    assert_eq!(log[0]["user_name"], "Command line");
}

#[tokio::test]
async fn limits_apply_everywhere() {
    let server = server().await;
    let (mut anna, mut ben) = two(&server).await;
    let input = json!({ "max_projects": 1, "max_tasks": 2, "max_keys": 1, "max_guest_links": 1 });
    anna.ok("PATCH", "/admin/options", input).await;
    let project = ben.project("One").await;
    let another = json!({ "name": "Two", "color": "teal", "layout": "list" });
    ben.err("POST", "/projects", another, 400).await;
    let task = |content: &str| json!({ "content": content, "project_id": project });
    let first = ben.task(task("a")).await;
    ben.task(task("b")).await;
    ben.err("POST", "/tasks", task("c"), 400).await;
    // Only open ones count.
    ben.ok(
        "POST",
        &format!("/tasks/{first}/complete"),
        json!({ "today": "2026-01-01" }),
    )
    .await;
    ben.task(task("c")).await;
    let import = |inbox: bool, count: usize| {
        let tasks: Vec<_> = (0..count)
            .map(|i| json!({ "task": { "content": format!("{i}") }, "comments": [] }))
            .collect();
        json!({ "projects": [{ "id": uuid::Uuid::new_v4().to_string(), "inbox": inbox, "name": "Import", "color": "teal", "layout": "list", "archived": false, "sections": [], "tasks": tasks }] })
    };
    ben.err("POST", "/import", import(false, 1), 400).await;
    ben.err("POST", "/import", import(true, 3), 400).await;
    ben.ok("POST", "/import", import(true, 2)).await;
    // Moving is a way in too, while restoring what was deleted stays possible.
    let loose = {
        let state = ben.state().await;
        let tasks = state["tasks"].as_array().unwrap();
        id(tasks.iter().find(|task| task["content"] == "0").unwrap())
    };
    let to = json!({ "project_id": project, "section_id": null });
    ben.err("PATCH", &format!("/tasks/{loose}"), to.clone(), 400)
        .await;
    let target = json!({ "task_id": loose, "project_id": project, "section_id": null });
    let order = json!({ "ids": [loose], "target": target });
    ben.err("POST", "/tasks/reorder", order, 400).await;
    // With everything that is below a task.
    let other = ben.state().await["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["content"] == "1")
        .map(id)
        .unwrap();
    ben.ok(
        "PATCH",
        &format!("/tasks/{other}"),
        json!({ "parent_id": loose }),
    )
    .await;
    anna.ok("PATCH", "/admin/options", json!({ "max_tasks": 3 }))
        .await;
    ben.err("PATCH", &format!("/tasks/{loose}"), to.clone(), 400)
        .await;
    anna.ok("PATCH", "/admin/options", json!({ "max_tasks": 4 }))
        .await;
    ben.ok("PATCH", &format!("/tasks/{loose}"), to).await;
    anna.ok("PATCH", "/admin/options", json!({ "max_tasks": 2 }))
        .await;
    let links = format!("/projects/{project}/links");
    let link = json!({ "name": "All", "view": true, "add": true });
    let made = token(&ben.ok("POST", &links, link.clone()).await);
    ben.err("POST", &links, link.clone(), 400).await;
    let input = json!({ "id": uuid::Uuid::new_v4().to_string(), "content": "Guest" });
    server
        .client()
        .err("POST", &format!("/shared/{made}/tasks"), input, 400)
        .await;

    // Without guest links, the ones that exist stop too.
    anna.ok(
        "PATCH",
        "/admin/options",
        json!({ "guest_links": false, "max_guest_links": 0 }),
    )
    .await;
    server
        .client()
        .err("GET", &format!("/shared/{made}"), NONE, 404)
        .await;
    ben.err("POST", &links, link, 403).await;
}

#[tokio::test]
async fn people_can_be_signed_out_and_deleted() {
    let server = server().await;
    let (mut anna, mut ben) = two(&server).await;
    let id = user_id(&mut ben).await;
    let own = ben.project("Own").await;
    let shared = ben.project("Shared").await;
    let task = ben
        .task(json!({ "content": "Stays", "project_id": shared, "assignee_id": id }))
        .await;
    ben.task(json!({ "content": "Goes", "project_id": own }))
        .await;
    let invite = token(
        &ben.ok("POST", &format!("/projects/{shared}/invites"), NONE)
            .await,
    );
    anna.ok("POST", &format!("/invites/{invite}/accept"), NONE)
        .await;

    let users = anna.ok("GET", "/admin/users", NONE).await["users"].clone();
    let row = users
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == id.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (&row["projects"], &row["open_tasks"], &row["sessions"]),
        (&json!(2), &json!(2), &json!(1))
    );
    assert!(row["last_active_at"].as_i64().unwrap() > now() - 60_000);

    let account = format!("/admin/users/{id}");
    anna.ok("POST", &format!("{account}/sign-out"), NONE).await;
    ben.err("GET", "/state", NONE, 401).await;
    // Takes two steps, and never works for yourself.
    anna.err("DELETE", &account, NONE, 400).await;
    let me = user_id(&mut anna).await;
    anna.err("DELETE", &format!("/admin/users/{me}"), NONE, 400)
        .await;
    anna.err("DELETE", "/admin/users/nobody", NONE, 404).await;
    anna.ok("PATCH", &account, json!({ "disabled": true }))
        .await;
    anna.ok("DELETE", &account, NONE).await;

    let state = anna.state().await;
    let projects: Vec<_> = state["projects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["is_inbox"] == false)
        .collect();
    assert_eq!(projects.len(), 1);
    assert_eq!(
        (&projects[0]["name"], &projects[0]["owner_id"]),
        (&json!("Shared"), &json!(me))
    );
    let task = anna.find(&task).await.unwrap();
    assert_eq!(
        (&task["content"], &task["assignee_id"]),
        (&json!("Stays"), &NONE)
    );
    let counts = anna.ok("GET", "/admin/statistics?today=0", NONE).await["counts"].clone();
    assert_eq!(
        (&counts["users"], &counts["tasks"], &counts["projects"]),
        (&json!(1), &json!(1), &json!(1))
    );

    // Everyone else, but not this session.
    let mut other = server.client();
    other
        .ok(
            "POST",
            "/auth/login",
            json!({ "email": "anna@example.com", "password": "correct horse" }),
        )
        .await;
    anna.ok("POST", "/admin/sign-out", NONE).await;
    other.err("GET", "/state", NONE, 401).await;
    anna.state().await;
}

#[tokio::test]
async fn counts_what_happened() {
    let server = server().await;
    let (mut anna, mut ben) = two(&server).await;
    let id = user_id(&mut ben).await;
    let task = ben.task(json!({ "content": "a" })).await;
    ben.task(json!({ "content": "b" })).await;
    ben.ok(
        "POST",
        &format!("/tasks/{task}/complete"),
        json!({ "today": "2026-01-01" }),
    )
    .await;
    anna.task(json!({ "content": "c" })).await;
    let sum = |rows: &Value, kind: &str| -> i64 {
        rows.as_array()
            .unwrap()
            .iter()
            .filter(|row| row[1] == kind)
            .map(|row| row[2].as_i64().unwrap())
            .sum()
    };
    let all = anna.ok("GET", "/admin/activity", NONE).await;
    assert_eq!((sum(&all, "added"), sum(&all, "completed")), (3, 1));
    let at = all[0][0].as_i64().unwrap();
    assert!(at <= now() && at > now() - 2 * 30 * 60_000);
    let one = anna
        .ok("GET", &format!("/admin/activity?user={id}"), NONE)
        .await;
    assert_eq!((sum(&one, "added"), sum(&one, "completed")), (2, 1));
    let path = format!("/admin/statistics?today={}", now() - 60_000);
    let shown = anna.ok("GET", &path, NONE).await;
    let counts = &shown["counts"];
    for (name, count) in [
        ("users", 2),
        ("active_today", 2),
        ("tasks", 3),
        ("open", 2),
        ("completed_today", 1),
        ("added_today", 3),
    ] {
        assert_eq!(counts[name], count, "{name}");
    }
    assert!(shown["server"]["database_bytes"].as_i64().unwrap() > 0);
}

#[tokio::test]
async fn runs_jobs() {
    let dir = std::env::temp_dir().join(format!("wobbo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = app_with(|config| {
        config.backup_dir = Some(dir.join("backups"));
        // One in memory can't be copied to a file.
        if config.database_url.starts_with("sqlite:") {
            config.database_url = format!("sqlite://{}/a.db?mode=rwc", dir.display());
        }
    })
    .await;
    let server = Server(app.clone().router());
    let (mut anna, mut ben) = two(&server).await;
    let task = ben.task(json!({ "content": "Old" })).await;
    ben.ok("DELETE", &format!("/tasks/{task}"), NONE).await;
    sqlx::query("UPDATE deleted_tasks SET deleted_at = $1")
        .bind(now() - 10 * 24 * 60 * 60 * 1000)
        .execute(&app.db)
        .await
        .unwrap();
    // On unless someone turns it off.
    let shown = anna.ok("GET", "/admin/options", NONE).await;
    assert_eq!(
        (
            &shown["options"]["backup_days"],
            &shown["options"]["keep_backups"]
        ),
        (&json!(1), &json!(7))
    );
    anna.ok("PATCH", "/admin/options", json!({ "backup_days": 0 }))
        .await;
    app.run_due_jobs().await.unwrap();
    assert_eq!(
        ben.ok("GET", "/trash", NONE)
            .await
            .as_array()
            .unwrap()
            .len(),
        1
    );
    anna.ok(
        "PATCH",
        "/admin/options",
        json!({ "keep_deleted_days": 7, "backup_days": 1, "keep_backups": 1 }),
    )
    .await;
    assert_eq!(ben.ok("GET", "/trash", NONE).await, json!([]));

    async fn run(anna: &mut Client<'_>, name: &str) -> Value {
        anna.ok("POST", &format!("/admin/jobs/{name}"), NONE).await;
        for _ in 0..1600 {
            let jobs = anna.ok("GET", "/admin/jobs", NONE).await;
            let job = jobs["jobs"]
                .as_array()
                .unwrap()
                .iter()
                .find(|job| job["name"] == name)
                .unwrap()
                .clone();
            if job["running"] == false && !job["last"]["finished_at"].is_null() {
                return job["last"].clone();
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("{name} doesn't finish");
    }
    for name in ["clean-up", "optimize", "webhooks"] {
        let last = run(&mut anna, name).await;
        assert_eq!(last["failed"], false, "{name}: {last}");
    }
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM deleted_tasks")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(left, 0);
    anna.err("POST", "/admin/jobs/nothing", NONE, 404).await;

    // Files of others in the same place are left alone.
    let root = dir.clone();
    let dir = dir.join("backups");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("mine.db"), "").unwrap();
    let database = match std::env::var("TEST_DATABASE_URL") {
        Ok(url) => url.rsplit('/').next().unwrap().to_owned(),
        Err(_) => "a".to_owned(),
    };
    let old = format!("backup-{database}-20200101-000000.db");
    std::fs::write(dir.join(&old), "").unwrap();
    // As if this has been in use since before that.
    sqlx::query("INSERT INTO server_options (id, value) VALUES (2, '0')")
        .execute(&app.db)
        .await
        .unwrap();
    app.run_due_jobs().await.unwrap();
    let shown = anna.ok("GET", "/admin/jobs", NONE).await;
    let backups = shown["backups"].clone();
    assert_eq!(backups.as_array().unwrap().len(), 1, "{backups}");
    assert!(dir.join("mine.db").exists());
    let name = backups[0]["name"].as_str().unwrap();
    assert_ne!(name, old);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(dir.join(name)).unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    let copy = sqlx::AnyPool::connect(&format!("sqlite://{}", dir.join(name).display()))
        .await
        .unwrap();
    let users: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users")
        .fetch_one(&copy)
        .await
        .unwrap();
    assert_eq!(users, 2);
    anna.ok("GET", &format!("/admin/backups/{name}"), NONE)
        .await;
    for bad in ["mine.db", "..%2Fmine.db", &old] {
        anna.err("GET", &format!("/admin/backups/{bad}"), NONE, 404)
            .await;
    }
    // Not due again.
    app.run_due_jobs().await.unwrap();
    assert_eq!(
        anna.ok("GET", "/admin/jobs", NONE).await["backups"],
        backups
    );
    // Unless someone took it away.
    std::fs::remove_file(dir.join(name)).unwrap();
    app.run_due_jobs().await.unwrap();
    let shown = anna.ok("GET", "/admin/jobs", NONE).await;
    assert_eq!(shown["backups"].as_array().unwrap().len(), 1);
    std::fs::remove_dir_all(root).unwrap();
}

/// What the log says, the latest first.
async fn actions(admin: &mut Client<'_>, query: &str) -> Vec<String> {
    let log = admin.ok("GET", &format!("/admin/log?{query}"), NONE).await;
    let entries = log["entries"].as_array().unwrap();
    entries
        .iter()
        .map(|entry| entry["action"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn logs_what_matters_for_security() {
    let server = server().await;
    let (mut anna, mut ben) = two(&server).await;
    let id = user_id(&mut ben).await;
    let wrong = json!({ "email": "ben@example.com", "password": "wrong" });
    server.client().err("POST", "/auth/login", wrong, 401).await;
    let nobody = json!({ "email": "eve@example.com", "password": "wrong" });
    server
        .client()
        .err("POST", "/auth/login", nobody, 401)
        .await;
    let right = json!({ "email": "ben@example.com", "password": "correct horse" });
    let mut other = server.client();
    other.ok("POST", "/auth/login", right).await;
    other.ok("POST", "/auth/logout", NONE).await;
    let project = ben.project("Secret plans").await;
    let share = json!({ "email": "anna@example.com" });
    ben.ok("POST", &format!("/projects/{project}/members"), share)
        .await;
    let link = json!({ "name": "Secret link", "view": true, "add": true });
    ben.ok("POST", &format!("/projects/{project}/links"), link)
        .await;
    let key = json!({ "name": "Script", "access": "read" });
    ben.ok("POST", "/me/keys", key).await;
    ben.ok("PATCH", "/me", json!({ "name": "=Ben" })).await;
    ben.ok("GET", "/export", NONE).await;
    ben.ok("DELETE", &format!("/projects/{project}"), NONE)
        .await;

    assert_eq!(
        actions(&mut anna, &format!("user={id}")).await,
        [
            "Deleted a project",
            "Exported their data",
            "Changed their name to =Ben",
            "Created an API key to read, for all projects",
            "Created a guest link to see, add tasks",
            "Shared a project with anna@example.com",
            "Signed out",
            "Signed in",
            "Failed to sign in",
            "Created an account with an invite",
        ]
    );
    let failed = ["Failed to sign in"; 2];
    assert_eq!(actions(&mut anna, "area=sign-in&q=FAILED").await, failed);
    assert_eq!(actions(&mut anna, "q=eve%40").await, failed[..1]);
    assert!(actions(&mut anna, "q=%25").await.is_empty());
    // Administrators don't get to see what others work on.
    assert!(actions(&mut anna, "q=secret").await.is_empty());

    // It outlives the account.
    let account = format!("/admin/users/{id}");
    anna.ok("PATCH", &account, json!({ "disabled": true }))
        .await;
    anna.ok("DELETE", &account, NONE).await;
    let left = actions(&mut anna, "q=ben%40example.com").await;
    assert_eq!(left.len(), 12, "{left:?}");
    let (_, headers, csv) = anna.raw("/admin/log.csv?q=exported").await;
    assert_eq!(headers["content-type"], "text/csv; charset=utf-8");
    assert!(
        csv.contains("\"data\",\"'=Ben\",\"ben@example.com\",\"unknown\",\"Exported their data\""),
        "{csv}"
    );
    assert_eq!(csv.lines().count(), 2);
}

#[tokio::test]
async fn finds_people_a_page_at_a_time() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let (mut anna, mut ben) = two(&server).await;
    for i in 0..120 {
        sqlx::query(
            "INSERT INTO users (id, email, name, is_admin, disabled, created_at, settings)
             VALUES ($1, $2, $3, 0, $4, $5, '{}')",
        )
        .bind(wobbo::db::new_id())
        .bind(format!("person{i:03}@example.com"))
        .bind(format!("Person {i:03}"))
        .bind(i64::from(i < 3))
        .bind(now())
        .execute(&app.db)
        .await
        .unwrap();
    }
    ben.task(json!({ "content": "One" })).await;
    let mut names = async |query: &str| {
        let page = anna.ok("GET", &format!("/admin/users?{query}"), NONE).await;
        let users = page["users"].as_array().unwrap();
        let names: Vec<_> = users
            .iter()
            .map(|user| user["name"].as_str().unwrap().to_owned())
            .collect();
        (page["total"].as_i64().unwrap(), names)
    };
    let (total, first) = names("sort=name").await;
    assert_eq!((total, first.len()), (122, 50));
    assert_eq!(first[..3], ["anna", "ben", "Person 000"]);
    let (_, last) = names("sort=name&offset=120").await;
    assert_eq!(last, ["Person 118", "Person 119"]);
    assert_eq!(names("sort=joined&limit=1").await.1, ["Person 119"]);
    assert_eq!(names("sort=tasks&limit=1").await.1, ["ben"]);
    assert_eq!(names("sort=completed&limit=1").await.0, 122);
    assert_eq!(names("limit=1").await.1, ["ben"]);
    assert_eq!(names("q=ON%20007").await, (1, vec!["Person 007".into()]));
    assert_eq!(names("q=_").await.0, 0);
    assert_eq!(names("only=admins").await, (1, vec!["anna".into()]));
    assert_eq!(names("only=disabled&sort=name").await.0, 3);
    anna.err("GET", "/admin/users?sort=password", NONE, 400)
        .await;
}

#[tokio::test]
async fn health_depends_on_the_database() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let ask = async || {
        use tower::ServiceExt;
        let request = axum::http::Request::get("/healthz");
        let request = request.body(axum::body::Body::empty()).unwrap();
        server.0.clone().oneshot(request).await.unwrap().status()
    };
    assert_eq!(ask().await, 200);
    app.db.close().await;
    assert_eq!(ask().await, 503);
}

#[tokio::test]
async fn tries_a_failed_backup_again() {
    let dir = std::env::temp_dir().join(format!("wobbo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let place = dir.join("backups");
    // A file where the directory should go.
    std::fs::write(&place, "").unwrap();
    let app = app_with(|config| {
        config.backup_dir = Some(place.clone());
        if config.database_url.starts_with("sqlite:") {
            config.database_url = format!("sqlite://{}/a.db?mode=rwc", dir.display());
        }
    })
    .await;
    let failed = async || {
        sqlx::query_scalar::<_, i64>("SELECT failed FROM jobs WHERE name = 'backup'")
            .fetch_one(&app.db)
            .await
            .unwrap()
    };
    app.run_due_jobs().await.unwrap();
    assert_eq!(failed().await, 1);
    std::fs::remove_file(&place).unwrap();
    // Not right away, as it can also be something that stays.
    app.run_due_jobs().await.unwrap();
    assert_eq!(failed().await, 1);
    sqlx::query("UPDATE jobs SET started_at = started_at - 2 * 60 * 60 * 1000")
        .execute(&app.db)
        .await
        .unwrap();
    app.run_due_jobs().await.unwrap();
    assert_eq!(failed().await, 0);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn keeps_backups_of_the_database_before() {
    let dir = std::env::temp_dir().join(format!("wobbo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = app_with(|config| {
        config.backup_dir = Some(dir.clone());
        if config.database_url.starts_with("sqlite:") {
            config.database_url = format!("sqlite://{}/a.db?mode=rwc", dir.display());
        }
    })
    .await;
    let server = Server(app.clone().router());
    app.run_due_jobs().await.unwrap();
    let first = app.backups().await.unwrap().remove(0).name;
    // Many more than it keeps, all from before this database was there.
    for day in 10..30 {
        let old = first.replace(
            &first[first.len() - 18..],
            &format!("202001{day}-120000.db"),
        );
        std::fs::write(dir.join(old), "").unwrap();
    }
    let again = async || {
        tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
        sqlx::query("UPDATE jobs SET started_at = 0")
            .execute(&app.db)
            .await
            .unwrap();
        app.run_due_jobs().await.unwrap();
        app.backups().await.unwrap().len()
    };
    assert_eq!(again().await, 22);
    let mut anna = server.register("anna", None).await;
    let keep = json!({ "keep_backups": 1 });
    anna.ok("PATCH", "/admin/options", keep).await;
    again().await;
    // Of its own only the last, and all of those before.
    assert_eq!(again().await, 21);
    // Also once the first account is gone.
    sqlx::query("UPDATE users SET created_at = created_at + 86400000")
        .execute(&app.db)
        .await
        .unwrap();
    assert_eq!(again().await, 21);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn metrics_need_a_token() {
    use tower::ServiceExt;
    let ask = async |app: App, token: Option<&str>| {
        let mut request = axum::http::Request::get("/metrics");
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let request = request.body(axum::body::Body::empty()).unwrap();
        let response = app.router().oneshot(request).await.unwrap();
        let status = response.status();
        let body = axum::body::to_bytes(response.into_body(), 100_000).await;
        (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
    };
    let off = app_with(|_| {}).await;
    assert_eq!(ask(off, Some("")).await.0, 404);

    let token = "a long and secret one";
    let app = app_with(|config| config.metrics_token = Some(token.into())).await;
    assert_eq!(ask(app.clone(), None).await.0, 401);
    assert_eq!(ask(app.clone(), Some("another")).await.0, 401);
    app.run_due_jobs().await.unwrap();
    let (status, text) = ask(app, Some(token)).await;
    assert_eq!(status, 200);
    for line in [
        "wobbo_accounts 0\n",
        "wobbo_job_failed{job=\"clean-up\"} 0\n",
    ] {
        assert!(text.contains(line), "{text}");
    }
}

#[tokio::test]
async fn restores_a_backup() {
    let dir = std::env::temp_dir().join(format!("wobbo-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = app_with(|config| {
        config.backup_dir = Some(dir.join("backups"));
        config.open_signup = true;
        if config.database_url.starts_with("sqlite:") {
            config.database_url = format!("sqlite://{}/a.db?mode=rwc", dir.display());
        }
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    anna.task(json!({ "content": "Old" })).await;
    app.run_due_jobs().await.unwrap();
    let jobs = anna.ok("GET", "/admin/jobs", NONE).await;
    assert_eq!(jobs["before_restore"], json!([]));
    let name = jobs["backups"][0]["name"].as_str().unwrap().to_owned();
    let path = format!("/admin/backups/{name}/restore");

    anna.task(json!({ "content": "New" })).await;
    let mut ben = server.register("ben", None).await;
    let id = user_id(&mut ben).await;
    let input = json!({ "is_admin": true });
    anna.ok("PATCH", &format!("/admin/users/{id}"), input).await;
    let shown = anna.ok("GET", &path, NONE).await;
    let expected = json!({ "accounts": 1, "tasks": 1, "accounts_now": 2, "tasks_now": 2, "yours": true, "needs_password": true });
    assert_eq!(shown, expected);
    // They would lose access with it.
    assert_eq!(ben.ok("GET", &path, NONE).await["yours"], false);

    // Nothing happens without the password, or without a backup.
    for input in [json!({}), json!({ "password": "wrong" })] {
        anna.err("POST", &path, input, 400).await;
    }
    let confirmed = json!({ "password": "correct horse" });
    for bad in ["mine.db", "..%2Fa.db", &name.replace("20", "19")] {
        let path = format!("/admin/backups/{bad}/restore");
        anna.err("GET", &path, NONE, 404).await;
        anna.err("POST", &path, confirmed.clone(), 404).await;
    }
    // Nor when what is there can't be saved first.
    use std::os::unix::fs::PermissionsExt;
    let allow = |mode| {
        let place = dir.join("backups");
        std::fs::set_permissions(place, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o500);
    anna.err("POST", &path, confirmed.clone(), 400).await;
    allow(0o700);
    assert_eq!(anna.state().await["tasks"].as_array().unwrap().len(), 2);

    let answer = anna.ok("POST", &path, confirmed.clone()).await;
    assert_eq!(anna.state().await["tasks"].as_array().unwrap().len(), 1);
    ben.err("GET", "/state", NONE, 401).await;
    assert_eq!(
        actions(&mut anna, "").await[0],
        format!("Restored the backup {name}")
    );
    // There is a way back.
    let jobs = anna.ok("GET", "/admin/jobs", NONE).await;
    // The job that made it was still busy then, which is no problem now.
    let halfway = (jobs["jobs"].as_array().unwrap().iter())
        .filter(|job| !job["last"].is_null() && job["last"]["finished_at"].is_null());
    assert_eq!(halfway.count(), 0, "{jobs}");
    let kept = jobs["before_restore"][0]["name"].clone();
    assert_eq!(kept, answer["kept"]);
    let path = format!("/admin/backups/{}/restore", kept.as_str().unwrap());
    anna.ok("POST", &path, confirmed).await;
    assert_eq!(anna.state().await["tasks"].as_array().unwrap().len(), 2);
    ben.ok("GET", "/admin/jobs", NONE).await;
    app.db.close().await;
    std::fs::remove_dir_all(dir).unwrap();
}
