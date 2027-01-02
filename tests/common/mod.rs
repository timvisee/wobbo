//! Runs a server and acts as its clients. It uses in-memory SQLite, or PostgreSQL
//! when TEST_DATABASE_URL is set. Each test gets its own database or schema.

// Not every test file needs all of this.
#![allow(dead_code)]

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use wobbo::{
    App,
    config::{Config, Proxies, Webhooks},
};

pub struct Server(pub Router);

/// A browser with a session.
pub struct Client<'a> {
    pub server: &'a Server,
    pub cookie: String,
    /// The account to do things with, for requests that mention it.
    pub user: Option<String>,
}

pub async fn app_with(change: impl FnOnce(&mut Config)) -> App {
    let database_url = match std::env::var("TEST_DATABASE_URL") {
        Err(_) => "sqlite::memory:".to_owned(),
        Ok(url) => {
            sqlx::any::install_default_drivers();
            let schema = format!("test_{}", uuid::Uuid::new_v4().simple());
            let db = sqlx::AnyPool::connect(&url).await.unwrap();
            sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA {schema}")))
                .execute(&db)
                .await
                .unwrap();
            format!("{url}?options=-csearch_path%3D{schema}")
        }
    };
    let mut config = Config {
        listen: String::new(),
        database_url,
        public_url: "http://localhost".into(),
        open_signup: false,
        verify_email: false,
        password_login: true,
        session_days: 90,
        webhooks: Webhooks::Admins,
        proxies: Proxies::Private,
        backup_dir: None,
        cache_dir: None,
        metrics_token: None,
        oidc: None,
        smtp: None,
        secret_key: Some("a secret for tests".into()),
        sync_api: "http://127.0.0.1:1".into(),
        demo: None,
        hide_sign_in: false,
    };
    change(&mut config);
    App::new(config).await.unwrap()
}

pub async fn server_with(change: impl FnOnce(&mut Config)) -> Server {
    Server(app_with(change).await.router())
}

pub async fn server() -> Server {
    server_with(|_| {}).await
}

impl Server {
    pub fn client(&self) -> Client<'_> {
        Client {
            server: self,
            cookie: String::new(),
            user: None,
        }
    }

    /// Register an account, `name@example.com`.
    pub async fn register(&self, name: &str, invite: Option<&str>) -> Client<'_> {
        let mut client = self.client();
        client
            .ok("POST", "/auth/register", registration(name, invite))
            .await;
        client
    }
}

pub fn registration(name: &str, invite: Option<&str>) -> Value {
    json!({ "email": format!("{name}@example.com"), "name": name, "password": "correct horse", "invite": invite })
}

impl Client<'_> {
    pub async fn call(&mut self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api{path}"))
            .header(header::COOKIE, &self.cookie)
            .header(header::USER_AGENT, "test");
        if let Some(user) = &self.user {
            request = request.header("x-wobbo-user", user);
        }
        // Just like the app, only describe what is there.
        let mut content = String::new();
        if !body.is_null() {
            request = request.header(header::CONTENT_TYPE, "application/json");
            content = body.to_string();
            request = request.header(header::CONTENT_LENGTH, content.len());
        }
        let request = request.body(Body::from(content)).unwrap();
        let response = self.server.0.clone().oneshot(request).await.unwrap();
        if let Some(cookie) = response.headers().get(header::SET_COOKIE) {
            let cookie = cookie.to_str().unwrap();
            assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
            self.cookie = cookie.split(';').next().unwrap().to_owned();
        }
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[track_caller]
    pub fn ok(&mut self, method: &str, path: &str, body: Value) -> impl Future<Output = Value> {
        let at = std::panic::Location::caller();
        async move {
            let (status, value) = self.call(method, path, body).await;
            assert!(status.is_success(), "{at}: {status} {value}");
            value
        }
    }

    #[track_caller]
    pub fn err(
        &mut self,
        method: &str,
        path: &str,
        body: Value,
        expected: u16,
    ) -> impl Future<Output = ()> {
        let at = std::panic::Location::caller();
        async move {
            let (status, value) = self.call(method, path, body).await;
            assert_eq!(status.as_u16(), expected, "{at}: {value}");
        }
    }

    /// Fetch something that isn't JSON.
    pub async fn raw(&mut self, path: &str) -> (StatusCode, HeaderMap, String) {
        let request = Request::builder()
            .uri(format!("/api{path}"))
            .header(header::COOKIE, &self.cookie)
            .body(Body::empty())
            .unwrap();
        let response = self.server.0.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let body = body.collect().await.unwrap().to_bytes();
        let text = String::from_utf8(body.to_vec()).unwrap();
        (parts.status, parts.headers, text)
    }

    pub async fn state(&mut self) -> Value {
        self.ok("GET", "/state", Value::Null).await
    }

    pub async fn task(&mut self, body: Value) -> String {
        id(&self.ok("POST", "/tasks", body).await)
    }

    pub async fn project(&mut self, name: &str) -> String {
        id(&self
            .ok(
                "POST",
                "/projects",
                json!({ "name": name, "color": "teal", "layout": "board" }),
            )
            .await)
    }

    pub async fn find(&mut self, task: &str) -> Option<Value> {
        let state = self.state().await;
        let tasks = state["tasks"].as_array().unwrap();
        tasks.iter().find(|t| t["id"] == task).cloned()
    }
}

pub fn id(value: &Value) -> String {
    value["id"].as_str().unwrap().to_owned()
}

pub fn token(value: &Value) -> String {
    value["token"].as_str().unwrap().to_owned()
}
