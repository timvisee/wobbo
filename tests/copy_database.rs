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
