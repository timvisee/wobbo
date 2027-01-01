//! Copying everything between databases.

mod common;

use common::*;
use serde_json::json;
use wobbo::transfer::{copy, dump};

fn temporary() -> (std::path::PathBuf, String) {
    let name = format!("wobbo-test-{}.db", uuid::Uuid::new_v4());
    let path = std::env::temp_dir().join(name);
    let url = format!("sqlite://{}?mode=rwc", path.display());
    (path, url)
}

#[tokio::test]
async fn copies_there_and_back() {
    // PostgreSQL when that is tested, or else SQLite in all three places.
    let (between_file, between_sqlite) = temporary();
    let postgres = std::env::var("TEST_DATABASE_URL").is_ok();
    let (from_file, from) = temporary();
    let (back_file, back) = temporary();

    let app = app_with(|config| config.database_url = from.clone()).await;
    app.demo("plenty of examples").await.unwrap();
    app.db.close().await;
    // A server ran on this one already, which leaves triggers and options.
    let mut between = String::new();
    app_with(|config| {
        if !postgres {
            config.database_url = between_sqlite;
        }
        between = config.database_url.clone();
    })
    .await
    .db
    .close()
    .await;

    let original = dump(&from).await.unwrap();
    let tasks = original.iter().find(|(name, _)| name == "tasks").unwrap();
    for column in ["parent_id", "waits_for"] {
        let set = format!("{column}=Some");
        assert!(tasks.1.iter().any(|row| row.contains(&set)), "{column}");
    }
    let copied = copy(&from, &between).await.unwrap();
    for ((name, count), (table, rows)) in copied.iter().zip(&original) {
        assert_eq!((name, *count), (table, rows.len() as i64));
    }
    assert_eq!(dump(&between).await.unwrap(), original);
    copy(&between, &back).await.unwrap();
    assert_eq!(dump(&back).await.unwrap(), original);
    assert_eq!(dump(&from).await.unwrap(), original);

    for url in [between, back] {
        // Not on top of something else.
        assert!(copy(&from, &url).await.is_err());
        let app = app_with(|config| config.database_url = url).await;
        let recorded: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM task_changes")
            .fetch_one(&app.db)
            .await
            .unwrap();
        assert_eq!(recorded, 0);
        let server = Server(app.clone().router());
        let mut robin = server.client();
        let login = json!({ "email": "robin@example.com", "password": "plenty of examples" });
        robin.ok("POST", "/auth/login", login).await;
        assert!(!robin.state().await["tasks"].as_array().unwrap().is_empty());
        app.db.close().await;
    }
    for file in [from_file, between_file, back_file] {
        std::fs::remove_file(file).ok();
    }
}

#[tokio::test]
async fn a_missing_database_is_not_created() {
    let (from_file, from) = temporary();
    let (to_file, to) = temporary();
    assert!(copy(&from, &to).await.is_err());
    assert!(!from_file.exists() && !to_file.exists());
}

#[tokio::test]
async fn a_backup_can_be_put_back() {
    let (from_file, from) = temporary();
    let postgres = std::env::var("TEST_DATABASE_URL").is_ok();
    let mut original = String::new();
    let app = app_with(|config| {
        if !postgres {
            config.database_url = from;
        }
        original = config.database_url.clone();
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let parent = anna.task(json!({ "content": "Pack" })).await;
    anna.task(json!({ "content": "Socks", "parent_id": parent }))
        .await;
    // A name that means something in an address.
    let backup = std::env::temp_dir().join(format!("wobbo 100% {}?.db", uuid::Uuid::new_v4()));
    app.backup(&backup).await.unwrap();
    // Never on top of something else.
    assert!(app.backup(&backup).await.is_err());
    app.db.close().await;
    // One file is all of it.
    for more in [".unfinished", "-wal", "-journal"] {
        let mut path = backup.clone().into_os_string();
        path.push(more);
        assert!(!std::path::Path::new(&path).exists(), "{more}");
    }

    let (plain_file, plain) = temporary();
    std::fs::rename(&backup, &plain_file).unwrap();
    let before = std::fs::read(&plain_file).unwrap();
    let mut back = String::new();
    let (back_file, back_sqlite) = temporary();
    let empty = app_with(|config| {
        if !postgres {
            config.database_url = back_sqlite;
        }
        back = config.database_url.clone();
    })
    .await;
    empty.db.close().await;
    copy(&plain, &back).await.unwrap();
    assert_eq!(dump(&back).await.unwrap(), dump(&original).await.unwrap());
    assert_eq!(std::fs::read(&plain_file).unwrap(), before);
    for file in [from_file, plain_file, back_file] {
        std::fs::remove_file(file).ok();
    }
}

#[tokio::test]
async fn an_older_backup_is_upgraded_on_the_way() {
    let (old_file, old) = temporary();
    let (new_file, new) = temporary();
    let db = wobbo::db::open(&old).await.unwrap();
    let some = wobbo::db::MIGRATOR.iter().take(8).cloned().collect();
    sqlx::migrate::Migrator::with_migrations(some)
        .run(&db)
        .await
        .unwrap();
    db.close().await;
    let before = std::fs::read(&old_file).unwrap();
    copy(&old, &new).await.unwrap();
    assert_eq!(std::fs::read(&old_file).unwrap(), before);
    assert!(new_file.exists());

    // There is no way back from a newer one.
    let db = wobbo::db::open(&new).await.unwrap();
    sqlx::query("UPDATE _sqlx_migrations SET version = 9999 WHERE version = 1")
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
    let (last_file, last) = temporary();
    let error = copy(&new, &last).await.unwrap_err().to_string();
    assert!(error.contains("newer version"), "{error}");
    assert!(!last_file.exists());
    for file in [old_file, new_file] {
        std::fs::remove_file(file).ok();
    }
}

/// What is in a database, apart from what restoring itself leaves.
async fn contents(url: &str) -> Vec<(String, Vec<String>)> {
    let mut all = dump(url).await.unwrap();
    all.retain(|(table, _)| !["audit_log", "server_options"].contains(&table.as_str()));
    all
}

#[tokio::test]
async fn restoring_replaces_everything_while_the_server_runs() {
    let (file, url) = temporary();
    let backups = std::env::temp_dir().join(format!("wobbo-backups-{}", uuid::Uuid::new_v4()));
    let postgres = std::env::var("TEST_DATABASE_URL").is_ok();
    let mut used = String::new();
    let app = app_with(|config| {
        if !postgres {
            config.database_url = url;
        }
        config.backup_dir = Some(backups.clone());
        used = config.database_url.clone();
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let parent = anna.task(json!({ "content": "Pack" })).await;
    anna.task(json!({ "content": "Socks", "parent_id": parent }))
        .await;
    std::fs::create_dir(&backups).unwrap();
    app.backup(&backups.join("monday.db")).await.unwrap();
    let before = contents(&used).await;

    anna.task(json!({ "content": "Later" })).await;
    let invite = anna.ok("POST", "/invites", json!(null)).await;
    let mut bob = server.register("bob", Some(&token(&invite))).await;
    bob.task(json!({ "content": "Mine" })).await;
    let after = contents(&used).await;

    // Nothing changes when it isn't a backup.
    let broken = backups.join("broken.db");
    std::fs::write(&broken, "no database").unwrap();
    assert!(app.restore(&broken).await.is_err());
    assert!(app.restore(&backups.join("gone.db")).await.is_err());
    assert_eq!(contents(&used).await, after);

    // Like the command does, next to the server.
    let command = app_with(|config| {
        config.database_url = used.clone();
        config.backup_dir = Some(backups.clone());
    })
    .await;
    let found = command.find_backup(std::path::Path::new("monday.db"));
    assert_eq!(found, backups.join("monday.db"));
    let mut changes = app.hub_changes();
    let kept = command.restore(&found).await.unwrap().unwrap();
    assert_eq!(contents(&used).await, before);
    let tasks = anna.state().await["tasks"].as_array().unwrap().len();
    assert_eq!(tasks, 2);
    bob.err("GET", "/state", json!(null), 401).await;
    // Everyone who has it open gets to know that.
    app.refresh_options().await.unwrap();
    assert!(changes.try_recv().is_ok());
    app.refresh_options().await.unwrap();
    assert!(changes.try_recv().is_err());
    // Changing things works as before.
    anna.task(json!({ "content": "New" })).await;

    // And there is a way back.
    command.restore(&kept).await.unwrap();
    assert_eq!(contents(&used).await, after);
    command.db.close().await;
    app.db.close().await;
    std::fs::remove_dir_all(backups).ok();
    std::fs::remove_file(file).ok();
}

#[tokio::test]
async fn a_backup_lets_others_write() {
    if std::env::var("TEST_DATABASE_URL").is_ok() {
        return;
    }
    let (file, url) = temporary();
    let app = app_with(|config| config.database_url = url.clone()).await;
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    // Someone else reads all the time, as a backup does.
    let reader = wobbo::db::open(&url).await.unwrap();
    let mut reading = reader.begin().await.unwrap();
    let count = "SELECT COUNT(*) FROM tasks";
    let before: i64 = sqlx::query_scalar(count)
        .fetch_one(&mut *reading)
        .await
        .unwrap();
    let write = anna.task(json!({ "content": "Meanwhile" }));
    tokio::time::timeout(std::time::Duration::from_secs(5), write)
        .await
        .unwrap();
    let still: i64 = sqlx::query_scalar(count)
        .fetch_one(&mut *reading)
        .await
        .unwrap();
    assert_eq!(still, before);
    drop(reading);
    reader.close().await;
    // The server itself can be busy with something too.
    let backup = std::env::temp_dir().join(format!("wobbo-{}.db", uuid::Uuid::new_v4()));
    let busy = app.db.begin().await.unwrap();
    let copying = wobbo::transfer::inspect(&file);
    assert_eq!(copying.await.unwrap().1, 1);
    drop(busy);
    app.backup(&backup).await.unwrap();
    assert_eq!(wobbo::transfer::inspect(&backup).await.unwrap(), (1, 1));
    app.db.close().await;
    // One file is all of it once the server stops.
    assert!(!std::path::Path::new(&format!("{}-wal", file.display())).exists());
    for file in [file, backup] {
        std::fs::remove_file(file).ok();
    }
}

#[tokio::test]
async fn copies_from_where_nothing_can_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("wobbo-read-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&dir).unwrap();
    let url = format!("sqlite://{}/old.db?mode=rwc", dir.display());
    let app = app_with(|config| config.database_url = url.clone()).await;
    let server = Server(app.clone().router());
    server.register("anna", None).await;
    app.db.close().await;
    let allow = |mode| {
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    allow(0o500);
    let (file, to) = temporary();
    let copied = copy(&url, &to).await;
    allow(0o700);
    copied.unwrap();
    assert_eq!(dump(&to).await.unwrap(), dump(&url).await.unwrap());
    std::fs::remove_dir_all(dir).ok();
    std::fs::remove_file(file).ok();
}

/// The latest changes are in a log next to an SQLite database at first.
#[tokio::test]
async fn backups_have_what_is_only_in_the_log() {
    if std::env::var("TEST_DATABASE_URL").is_ok() {
        return;
    }
    let (file, url) = temporary();
    let app = app_with(|config| config.database_url = url.clone()).await;
    sqlx::raw_sql("PRAGMA wal_checkpoint(TRUNCATE)")
        .execute(&app.db)
        .await
        .unwrap();
    sqlx::raw_sql("PRAGMA wal_autocheckpoint = 0")
        .execute(&app.db)
        .await
        .unwrap();
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    anna.task(json!({ "content": "Only in the log" })).await;
    let log = format!("{}-wal", file.display());
    assert!(std::fs::metadata(&log).unwrap().len() > 0);
    // The file itself doesn't have it yet.
    let (bare, _) = temporary();
    std::fs::copy(&file, &bare).unwrap();
    assert_eq!(wobbo::transfer::inspect(&bare).await.unwrap(), (0, 0));

    let (backup, _) = temporary();
    app.backup(&backup).await.unwrap();
    // It's all in that one file, which needs nothing next to it.
    for end in ["-wal", "-shm"] {
        assert!(!std::path::Path::new(&format!("{}{end}", backup.display())).exists());
    }
    let (moved, _) = temporary();
    std::fs::rename(&backup, &moved).unwrap();
    assert_eq!(wobbo::transfer::inspect(&moved).await.unwrap(), (1, 1));
    app.db.close().await;
    for file in [file, bare, moved] {
        std::fs::remove_file(file).ok();
    }
}

#[tokio::test]
async fn nothing_gets_lost_while_restoring() {
    let (file, url) = temporary();
    let backups = std::env::temp_dir().join(format!("wobbo-backups-{}", uuid::Uuid::new_v4()));
    let app = app_with(|config| {
        if std::env::var("TEST_DATABASE_URL").is_err() {
            config.database_url = url;
        }
        config.backup_dir = Some(backups.clone());
    })
    .await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    for i in 0..300 {
        anna.task(json!({ "content": format!("Before {i}") })).await;
    }
    std::fs::create_dir(&backups).unwrap();
    let monday = backups.join("monday.db");
    app.backup(&monday).await.unwrap();

    // Adds tasks all the time, also during and after it.
    let done = std::sync::atomic::AtomicBool::new(false);
    let restore = async {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        let kept = app
            .restore(&monday)
            .await
            .unwrap_or_else(|error| panic!("{error:#}"))
            .unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        kept
    };
    let add = async {
        let mut added = vec![];
        while !done.load(std::sync::atomic::Ordering::Relaxed) {
            let input = json!({ "content": format!("During {}", added.len()) });
            added.push(anna.task(input).await);
        }
        added
    };
    let (kept, added) = tokio::join!(restore, add);
    let copy = sqlx::AnyPool::connect(&format!("sqlite://{}", kept.display()))
        .await
        .unwrap();
    let (mut replaced, mut later) = (0, 0);
    for id in &added {
        let sql = "SELECT COUNT(*) FROM tasks WHERE id = $1";
        let saved: i64 = sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&copy)
            .await
            .unwrap();
        let there: i64 = sqlx::query_scalar(sql)
            .bind(id)
            .fetch_one(&app.db)
            .await
            .unwrap();
        assert_eq!(saved + there, 1, "{id} of {}", added.len());
        replaced += saved;
        later += there;
    }
    assert!(replaced > 0 && later > 0, "{replaced} and {later}");
    copy.close().await;
    app.db.close().await;
    std::fs::remove_dir_all(backups).ok();
    std::fs::remove_file(file).ok();
}
