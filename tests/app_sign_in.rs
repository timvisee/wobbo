//! Signing in to the app through the browser.

mod common;

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use common::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const VERIFIER: &str = "a secret that only the app knows";

fn challenge() -> Value {
    json!({ "challenge": BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER)) })
}

async fn code(client: &mut Client<'_>) -> String {
    let answer = client.ok("POST", "/auth/app", challenge()).await;
    answer["code"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn the_app_gets_a_session_of_its_own() {
    let server = server().await;
    let mut browser = server.register("anna", None).await;
    let mut app = server.client();
    app.err("POST", "/auth/app", challenge(), 401).await;
    let code = code(&mut browser).await;
    let input = json!({ "code": code, "verifier": VERIFIER });
    app.ok("POST", "/auth/app/token", input.clone()).await;
    assert_eq!(app.state().await["user"]["name"], "anna");
    // Once, and apart from the one in the browser.
    let mut other = server.client();
    other.err("POST", "/auth/app/token", input, 400).await;
    app.ok("POST", "/auth/logout", Value::Null).await;
    browser.state().await;
}

#[tokio::test]
async fn a_code_is_worthless_without_the_secret() {
    let server = server().await;
    let mut browser = server.register("anna", None).await;
    let mut app = server.client();
    let first = code(&mut browser).await;
    let wrong = json!({ "code": first, "verifier": "something else" });
    app.err("POST", "/auth/app/token", wrong, 400).await;
    // There is no second try.
    let right = json!({ "code": first, "verifier": VERIFIER });
    app.err("POST", "/auth/app/token", right, 400).await;
    // Only the last one that was asked for works.
    let old = code(&mut browser).await;
    let new = code(&mut browser).await;
    let old = json!({ "code": old, "verifier": VERIFIER });
    app.err("POST", "/auth/app/token", old, 400).await;
    let new = json!({ "code": new, "verifier": VERIFIER });
    app.ok("POST", "/auth/app/token", new).await;
    let bad = json!({ "challenge": "short" });
    browser.err("POST", "/auth/app", bad, 400).await;
}

#[tokio::test]
async fn a_code_ends_with_the_session_that_made_it() {
    let server = server().await;
    let mut browser = server.register("anna", None).await;
    let mut app = server.client();
    // Someone else may have asked for it, which is why the password changes.
    let before = code(&mut browser).await;
    let change = json!({ "current": "correct horse", "password": "lamp tulip orbit" });
    browser.ok("POST", "/me/password", change).await;
    let input = json!({ "code": before, "verifier": VERIFIER });
    app.err("POST", "/auth/app/token", input, 400).await;
    let after = json!({ "code": code(&mut browser).await, "verifier": VERIFIER });
    app.ok("POST", "/auth/app/token", after).await;
}
