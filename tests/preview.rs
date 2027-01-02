//! What chat apps show for a link to this server.

mod common;

use axum::{
    body::Body,
    http::{Request, header},
};
use common::*;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;

async fn page(server: &Server, path: &str) -> String {
    // Also for those who accept what was compressed before, which is without the tags.
    let request = Request::get(path)
        .header(header::ACCEPT_ENCODING, "br")
        .body(Body::empty())
        .unwrap();
    let response = server.0.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), 200, "{path}");
    let body = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8(body.to_vec()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn links_have_a_picture_of_their_own() {
    let server = server().await;
    for (path, image, title) in [
        ("/", "wobbo", "Wobbo"),
        ("/today", "wobbo", "Wobbo"),
        ("/shared/secret", "shared", "A shared list"),
        ("/wall/secret", "wall", "Wall display"),
        ("/invite/secret", "invite", "You’re invited to Wobbo"),
    ] {
        let page = page(&server, path).await;
        let image = format!("content=\"http://localhost/preview/{image}.png\"");
        assert!(page.contains(&image), "{path}: {page}");
        let title = format!("property=\"og:title\" content=\"{title}\"");
        assert!(page.contains(&title), "{path}: {page}");
        // Those who keep previews don't need the link itself.
        assert!(!page.contains("secret"), "{path}");
        assert_eq!(page.matches("</head>").count(), 1, "{path}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn links_that_work_show_a_name() {
    let cache = std::env::temp_dir().join(format!("wobbo-cache-{}", std::process::id()));
    let folder = cache.join("previews");
    let app = app_with(|config| config.cache_dir = Some(cache.clone())).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let id = anna.project("Groceries & <more>").await;
    let mut tokens = Vec::new();
    for input in [
        json!({ "name": "Shop", "view": true }),
        json!({ "name": "Ask us", "add": true }),
        json!({ "name": "Shop", "view": true, "password": "open sesame" }),
    ] {
        let path = format!("/projects/{id}/links");
        tokens.push(token(&anna.ok("POST", &path, input).await));
    }
    let [open, add, locked] = &tokens[..] else {
        unreachable!()
    };
    let path = format!("/projects/{id}/invites");
    let invite = token(&anna.ok("POST", &path, json!({})).await);

    let html = page(&server, &format!("/shared/{open}")).await;
    assert!(
        html.contains("og:title\" content=\"Groceries &amp; &lt;more&gt;\""),
        "{html}"
    );
    assert!(
        html.contains(&format!("/preview/shared/{open}\"")),
        "{html}"
    );
    // Guests who can only add tasks don't get to know the project.
    let html = page(&server, &format!("/shared/{add}")).await;
    assert!(
        html.contains("content=\"Ask us\"") && !html.contains("Groceries"),
        "{html}"
    );
    let html = page(&server, &format!("/shared/{locked}")).await;
    assert!(
        html.contains("A shared list") && !html.contains("Groceries"),
        "{html}"
    );
    let html = page(&server, &format!("/invite/{invite}")).await;
    assert!(html.contains("invited you to Groceries &amp;"), "{html}");

    for (path, status) in [
        (format!("/preview/shared/{open}"), 200),
        (format!("/preview/shared/{open}"), 200),
        (format!("/preview/invite/{invite}"), 200),
        (format!("/preview/shared/{locked}"), 404),
        ("/preview/wall/gone".into(), 404),
        ("/preview/wobbo/gone".into(), 404),
    ] {
        let request = Request::get(&path).body(Body::empty()).unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), status, "{path}");
        if status == 200 {
            assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
            let picture = response.into_body().collect().await.unwrap().to_bytes();
            assert!(picture.starts_with(b"\x89PNG") && picture.len() < 300_000);
        }
    }

    // A new name shows right away, and nothing is left once the project is gone.
    let picture = async || {
        let request = Request::get(format!("/preview/shared/{open}"));
        let request = request.body(Body::empty()).unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, bytes)
    };
    // Of the same link, without its secret in the name.
    let files = || {
        let files = std::fs::read_dir(&folder).unwrap().flatten();
        let names = files.map(|file| file.file_name().into_string().unwrap());
        let names: Vec<_> = names.filter(|name| name != "notes.png").collect();
        assert!(!names.iter().any(|name| name.contains(open.as_str())));
        names
    };
    let before = picture().await;
    assert_eq!(files().len(), 2);
    assert!(before == picture().await);
    let path = format!("/projects/{id}");
    anna.ok("PATCH", &path, json!({ "name": "Shopping" })).await;
    let after = picture().await;
    assert!(after.0 == 200 && after != before);
    assert_eq!(files().len(), 2);
    // Files of others stay, and pictures go after an hour.
    std::fs::write(folder.join("notes.png"), "Mine").unwrap();
    let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3700);
    for name in files() {
        let file = std::fs::File::options()
            .write(true)
            .open(folder.join(name))
            .unwrap();
        file.set_modified(long_ago).unwrap();
    }
    assert!(after == picture().await);
    assert_eq!(files().len(), 1);
    assert!(folder.join("notes.png").exists());
    anna.ok("DELETE", &path, json!({})).await;
    assert_eq!(picture().await.0, 404);
    assert!(files().is_empty());
    std::fs::remove_dir_all(&cache).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_work_without_a_place_to_keep_them() {
    // Nobody can make a folder in there.
    for cache in [None, Some("/dev/null".into())] {
        let server = server_with(|config| config.cache_dir = cache).await;
        let mut anna = server.register("anna", None).await;
        let id = anna.project("Groceries").await;
        let path = format!("/projects/{id}/links");
        let link = json!({ "name": "Shop", "view": true });
        let token = token(&anna.ok("POST", &path, link).await);
        let request = Request::get(format!("/preview/shared/{token}"));
        let request = request.body(Body::empty()).unwrap();
        let response = server.0.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), 200);
    }
}
