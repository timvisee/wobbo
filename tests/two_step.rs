mod common;

use common::*;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};

/// What an authenticator app shows, now or some periods later.
fn code(secret: &str, later: i64) -> String {
    let alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let bits: String = secret
        .chars()
        .map(|c| format!("{:05b}", alphabet.find(c).unwrap()))
        .collect();
    let key: Vec<u8> = (0..bits.len() / 8)
        .map(|i| u8::from_str_radix(&bits[i * 8..i * 8 + 8], 2).unwrap())
        .collect();
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&key).unwrap();
    mac.update(&(chrono::Utc::now().timestamp() / 30 + later).to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let at = usize::from(hash[19] & 15);
    let number = u32::from_be_bytes(hash[at..at + 4].try_into().unwrap()) & 0x7fff_ffff;
    format!("{:06}", number % 1_000_000)
}

const PASSWORD: &str = "correct horse";

fn login(name: &str, code: Option<&str>) -> Value {
    json!({ "email": format!("{name}@example.com"), "password": PASSWORD, "code": code })
}

/// Turn it on. Gives the secret and backup codes. The code of the previous
/// period is used for it.
async fn turn_on(client: &mut Client<'_>) -> (String, Vec<String>) {
    let started = client
        .ok("POST", "/me/two-step", json!({ "password": PASSWORD }))
        .await;
    let secret = started["secret"].as_str().unwrap().to_owned();
    let codes: Vec<String> = serde_json::from_value(started["codes"].clone()).unwrap();
    assert_eq!(codes.len(), 10);
    // Not before it's finished.
    assert_eq!(client.state().await["user"]["two_step"], false);
    client
        .err("PUT", "/me/two-step", json!({ "code": "abc" }), 400)
        .await;
    let first = json!({ "code": code(&secret, -1) });
    client.ok("PUT", "/me/two-step", first.clone()).await;
    client.err("PUT", "/me/two-step", first, 400).await;
    assert_eq!(client.state().await["user"]["two_step"], true);
    (secret, codes)
}

#[tokio::test]
async fn signing_in_takes_a_code() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let wrong = json!({ "password": "something else" });
    anna.err("POST", "/me/two-step", wrong, 400).await;
    let (secret, codes) = turn_on(&mut anna).await;
    // Not twice, as that would replace the secret.
    let again = json!({ "password": PASSWORD });
    anna.err("POST", "/me/two-step", again, 400).await;

    let mut phone = server.client();
    let asked = phone.ok("POST", "/auth/login", login("anna", None)).await;
    assert_eq!(asked, json!({ "code_required": true }));
    phone.err("GET", "/state", Value::Null, 401).await;
    // The password still has to be right.
    let mut other = login("anna", Some(&code(&secret, 0)));
    other["password"] = json!("something else");
    phone.err("POST", "/auth/login", other, 401).await;
    phone
        .err("POST", "/auth/login", login("anna", Some("12345")), 400)
        .await;
    phone.err("GET", "/state", Value::Null, 401).await;
    let now = code(&secret, 0);
    let spaced = format!("{} {}", &now[..3], &now[3..]);
    phone
        .ok("POST", "/auth/login", login("anna", Some(&spaced)))
        .await;
    phone.state().await;
    // Each code works once, also for whoever looked along.
    let mut thief = server.client();
    thief
        .err("POST", "/auth/login", login("anna", Some(&now)), 400)
        .await;

    // Backup codes too.
    let typed = codes[0].to_uppercase().replace('-', " ");
    let used = login("anna", Some(&typed));
    let signed_in = thief.ok("POST", "/auth/login", used.clone()).await;
    assert_eq!(signed_in["codes_left"], 9);
    server.client().err("POST", "/auth/login", used, 400).await;
    let shown = anna.ok("GET", "/me/two-step", Value::Null).await;
    assert_eq!(shown, json!({ "enabled": true, "codes_left": 9 }));

    // Changing it takes both.
    let without = json!({ "password": PASSWORD, "code": "" });
    anna.err("POST", "/me/two-step/codes", without.clone(), 400)
        .await;
    anna.err("POST", "/me/two-step/off", without, 400).await;
    let both = json!({ "password": "something else", "code": codes[1] });
    anna.err("POST", "/me/two-step/off", both, 400).await;
    let both = json!({ "password": PASSWORD, "code": codes[1] });
    let renewed = anna.ok("POST", "/me/two-step/codes", both).await;
    let old = json!({ "password": PASSWORD, "code": codes[2] });
    anna.err("POST", "/me/two-step/off", old, 400).await;
    let new = json!({ "password": PASSWORD, "code": renewed["codes"][0] });
    anna.ok("POST", "/me/two-step/off", new).await;
    server
        .client()
        .ok("POST", "/auth/login", login("anna", None))
        .await;
}

#[tokio::test]
async fn codes_can_not_be_guessed() {
    let server = server().await;
    let mut anna = server.register("anna", None).await;
    let (_, codes) = turn_on(&mut anna).await;
    let mut thief = server.client();
    for _ in 0..5 {
        let guess = login("anna", Some("nothing"));
        thief.err("POST", "/auth/login", guess, 400).await;
    }
    // Not even a right one now.
    let right = login("anna", Some(&codes[0]));
    thief.err("POST", "/auth/login", right, 429).await;
    let log = anna.ok("GET", "/admin/log", Value::Null).await.to_string();
    assert!(log.contains("Entered a wrong code"), "{log}");
}

#[tokio::test]
async fn a_password_link_is_no_way_around() {
    let server = server().await;
    let mut admin = server.register("anna", None).await;
    let invite = token(&admin.ok("POST", "/invites", Value::Null).await);
    let mut bob = server.register("bob", Some(&invite)).await;
    let (_, codes) = turn_on(&mut bob).await;
    let bob_id = id(&bob.state().await["user"]);
    let user = format!("/admin/users/{bob_id}");
    let shown = admin.ok("GET", &user, Value::Null).await;
    assert_eq!(shown["two_step"], true);

    let reset = token(
        &admin
            .ok("POST", &format!("{user}/reset"), Value::Null)
            .await,
    );
    let mut visitor = server.client();
    let page = visitor
        .ok("GET", &format!("/auth/reset/{reset}"), Value::Null)
        .await;
    assert_eq!(page["two_step"], true);
    let mut body = json!({ "token": reset, "password": "a new password" });
    visitor.err("POST", "/auth/reset", body.clone(), 400).await;
    body["code"] = json!(codes[0]);
    visitor.ok("POST", "/auth/reset", body).await;

    // Only administrators can turn it off for others, and not for themselves.
    let path = format!("{user}/two-step");
    visitor.err("DELETE", &path, Value::Null, 403).await;
    let admin_id = id(&admin.state().await["user"]);
    let own = format!("/admin/users/{admin_id}/two-step");
    admin.err("DELETE", &own, Value::Null, 400).await;
    admin.ok("DELETE", &path, Value::Null).await;
    let shown = admin.ok("GET", &user, Value::Null).await;
    assert_eq!(shown["two_step"], false);
    let login = json!({ "email": "bob@example.com", "password": "a new password" });
    let mut phone = server.client();
    phone.ok("POST", "/auth/login", login).await;
    phone.state().await;
}

#[tokio::test]
async fn staying_signed_in_can_be_shortened() {
    let app = app_with(|_| {}).await;
    let server = Server(app.clone().router());
    let mut anna = server.register("anna", None).await;
    let options = json!({ "session_days": 2 });
    anna.ok("PATCH", "/admin/options", options).await;
    let longest: i64 = sqlx::query_scalar("SELECT MAX(expires_at) FROM sessions")
        .fetch_one(&app.db)
        .await
        .unwrap();
    let days = (longest - chrono::Utc::now().timestamp_millis()) as f64 / 86_400_000.0;
    assert!((1.9..=2.0).contains(&days), "{days}");
    anna.state().await;
}
