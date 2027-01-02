//! Fills an empty server with examples, to try it out or to take screenshots.
//!
//! This uses the same requests as the app, so the examples are always valid. All
//! dates are relative to today.

use anyhow::{Context, Result, ensure};
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, header},
};
use chrono::{Days, Local, NaiveDate, TimeZone};
use serde_json::{Value, json};
use tower::ServiceExt;

use crate::{App, db::now};

/// The first one is administrator.
const PEOPLE: [(&str, &str); 3] = [
    ("Robin", "robin@example.com"),
    ("Sam", "sam@example.com"),
    ("Alex", "alex@example.com"),
];

/// Someone who is signed in.
struct Person {
    server: Router,
    cookie: String,
    id: String,
}

impl Person {
    async fn call(&mut self, method: &str, path: &str, body: Value) -> Result<Value> {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api{path}"))
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::USER_AGENT, "wobbo demo")
            .body(if body.is_null() {
                Body::empty()
            } else {
                Body::from(body.to_string())
            })?;
        let response = self.server.clone().oneshot(request).await?;
        if let Some(cookie) = response.headers().get(header::SET_COOKIE) {
            let cookie = cookie.to_str()?.split(';').next();
            self.cookie = cookie.unwrap_or_default().to_owned();
        }
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await?;
        let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        ensure!(status.is_success(), "{method} {path}: {status} {value}");
        Ok(value)
    }

    async fn post(&mut self, path: &str, body: Value) -> Result<Value> {
        self.call("POST", path, body).await
    }

    /// Adds something, and returns its ID.
    async fn add(&mut self, path: &str, body: Value) -> Result<String> {
        let added = self.post(path, body).await?;
        let id = added["id"].as_str().context("missing ID")?;
        Ok(id.to_owned())
    }

    async fn project(
        &mut self,
        project: Value,
        sections: &[&str],
    ) -> Result<(String, Vec<String>)> {
        let id = self.add("/projects", project).await?;
        let mut ids = Vec::new();
        for name in sections {
            let path = format!("/projects/{id}/sections");
            ids.push(self.add(&path, json!({ "name": name })).await?);
        }
        Ok((id, ids))
    }

    /// Adds a task with some more details, a few days ago.
    async fn task(&mut self, project: &str, content: &str, details: Value) -> Result<String> {
        let mut task = json!({ "project_id": project, "content": content, "at": moment(-5, 9) });
        let details = details.as_object().cloned().unwrap_or_default();
        task.as_object_mut().expect("is an object").extend(details);
        self.add("/tasks", task).await
    }

    async fn complete(
        &mut self,
        task: &str,
        date: Option<&str>,
        days: i64,
        hour: u32,
    ) -> Result<()> {
        let input = json!({ "today": day(days), "due_date": date, "at": moment(days, hour) });
        self.post(&format!("/tasks/{task}/complete"), input).await?;
        Ok(())
    }

    async fn comment(&mut self, task: &str, content: &str, days: i64, hour: u32) -> Result<()> {
        let input = json!({ "content": content, "at": moment(days, hour) });
        self.post(&format!("/tasks/{task}/comments"), input).await?;
        Ok(())
    }
}

fn date(days: i64) -> NaiveDate {
    let today = Local::now().date_naive();
    let count = Days::new(days.unsigned_abs());
    if days < 0 {
        today - count
    } else {
        today + count
    }
}

/// A date, a number of days from today.
fn day(days: i64) -> String {
    date(days).to_string()
}

fn moment(days: i64, hour: u32) -> i64 {
    let at = date(days).and_hms_opt(hour, 12, 0).expect("is a time");
    let at = Local.from_local_datetime(&at).earliest();
    // Clocks can skip an hour, and later today hasn't happened yet.
    at.map_or(now(), |at| at.timestamp_millis()).min(now())
}

/// Returns the email addresses of the accounts, which all have this password.
pub async fn fill(app: &App, password: &str) -> Result<Vec<&'static str>> {
    // Waiting for the disk after each of the many changes takes a minute on some.
    // There is only one connection, see db.rs, so this counts for all of it.
    let is_sqlite = app.config.database_url.starts_with("sqlite");
    if is_sqlite {
        sqlx::raw_sql("PRAGMA synchronous = OFF")
            .execute(&app.db)
            .await?;
    }
    let people = add_all(app, password).await;
    if is_sqlite {
        sqlx::raw_sql("PRAGMA synchronous = FULL")
            .execute(&app.db)
            .await?;
    }
    people
}

async fn add_all(app: &App, password: &str) -> Result<Vec<&'static str>> {
    let server = app.clone().router();
    let visitor = || Person {
        server: server.clone(),
        cookie: String::new(),
        id: String::new(),
    };
    let setup = visitor().call("GET", "/auth", Value::Null).await?;
    ensure!(
        setup["needs_setup"] == true,
        "This needs an empty database, and this one has accounts already"
    );

    let mut people = Vec::new();
    let mut invite = Value::Null;
    for (name, email) in PEOPLE {
        let mut person = visitor();
        let account =
            json!({ "name": name, "email": email, "password": password, "invite": invite });
        person.post("/auth/register", account).await?;
        let state = person.call("GET", "/state", Value::Null).await?;
        person.id = state["user"]["id"]
            .as_str()
            .context("missing ID")?
            .to_owned();
        if people.is_empty() {
            let link = person.post("/invites", json!({ "max_uses": 2 })).await?;
            invite = link["token"].clone();
        }
        people.push(person);
    }
    let [robin, sam, alex] = &mut people[..] else {
        unreachable!()
    };

    for (name, color, favorite) in [
        ("errand", "orange", true),
        ("phone", "blue", false),
        ("computer", "purple", false),
        ("quick", "green", true),
    ] {
        let label = json!({ "name": name, "color": color, "favorite": favorite });
        robin.call("PUT", "/labels", label).await?;
    }

    home(robin, sam).await?;
    groceries(robin, sam).await?;
    trip(robin, sam).await?;
    website(robin, alex).await?;
    personal(robin).await?;
    extras(robin).await?;
    Ok(PEOPLE.map(|(_, email)| email).to_vec())
}

/// Chores, with taking turns and flexible repeats.
async fn home(robin: &mut Person, sam: &mut Person) -> Result<()> {
    let look = json!({ "tint": "green", "header": "garden", "emoji": "🏡" });
    let project = json!({ "name": "Home", "color": "green", "layout": "list", "look": look });
    let (home, sections) = robin
        .project(project, &["Kitchen", "Garden", "Paperwork"])
        .await?;
    let (kitchen, garden, paperwork) = (&sections[0], &sections[1], &sections[2]);
    robin
        .post(
            &format!("/projects/{home}/members"),
            json!({ "email": "sam@example.com" }),
        )
        .await?;

    let turns = json!([robin.id, sam.id]);
    robin.task(&home, "Take out the bins", json!({
        "due_date": day(0), "due_time": "19:30", "recurrence": "FREQ=WEEKLY", "turns": turns, "assignee_id": robin.id, "labels": ["quick"],
    })).await?;
    robin.task(&home, "Vacuum the living room", json!({
        "due_date": day(1), "recurrence": "FREQ=WEEKLY", "turns": turns, "assignee_id": sam.id,
    })).await?;
    // Done a while ago, so now is a good time again.
    let oven = robin.task(&home, "Clean the oven", json!({
        "section_id": kitchen, "due_date": day(-13), "recurrence": "FREQ=WEEKLY;INTERVAL=2;FLEX=1", "at": moment(-40, 10),
    })).await?;
    robin.complete(&oven, Some(&day(-13)), -13, 11).await?;
    robin
        .task(
            &home,
            "Descale the coffee machine",
            json!({
                "section_id": kitchen, "due_date": day(16), "recurrence": "FREQ=MONTHLY;FLEX=1",
            }),
        )
        .await?;
    robin.task(&home, "Replace the light above the stove", json!({
        "section_id": kitchen, "due_date": day(-2), "priority": 3, "labels": ["errand"], "assignee_id": robin.id,
    })).await?;

    let plants = robin.task(&home, "Water the plants", json!({
        "section_id": garden, "due_date": day(0), "recurrence": "FREQ=DAILY;INTERVAL=3", "assignee_id": sam.id,
    })).await?;
    robin
        .comment(
            &plants,
            "The fern likes a bit less than the others.",
            -3,
            18,
        )
        .await?;
    sam.comment(&plants, "Noted! It looks happier already.", -2, 8)
        .await?;
    sam.task(
        &home,
        "Feed the plants",
        json!({ "section_id": garden, "waits_for": plants }),
    )
    .await?;
    robin
        .task(
            &home,
            "Prune the roses",
            json!({
                "section_id": garden, "due_date": day(24), "wait_until": day(17),
            }),
        )
        .await?;

    robin.task(&home, "Pay the rent", json!({
        "section_id": paperwork, "due_date": day(3), "recurrence": "FREQ=MONTHLY", "priority": 1,
    })).await?;
    let insurance = robin.task(&home, "Compare home insurance", json!({
        "section_id": paperwork, "due_date": day(6), "priority": 2, "labels": ["computer"],
        "description": "The current one ends next month. Notes are at https://example.com/insurance",
    })).await?;
    for (name, done) in [
        ("Find the current policy", true),
        ("Ask for three offers", false),
        ("Cancel the old one", false),
    ] {
        let task = robin
            .task(&home, name, json!({ "parent_id": insurance }))
            .await?;
        if done {
            robin.complete(&task, None, -1, 20).await?;
        }
    }
    Ok(())
}

/// A shopping list that can be used without an account.
async fn groceries(robin: &mut Person, sam: &mut Person) -> Result<()> {
    let look = json!({ "tint": "orange", "header": "kitchen", "emoji": "🛒" });
    let project = json!({ "name": "Groceries", "color": "orange", "layout": "list", "look": look });
    let (groceries, sections) = robin.project(project, &["Vegetables", "Fridge"]).await?;
    robin
        .call(
            "PATCH",
            &format!("/projects/{groceries}"),
            json!({ "favorite": true, "view": { "completed": true } }),
        )
        .await?;
    robin
        .post(
            &format!("/projects/{groceries}/members"),
            json!({ "email": "sam@example.com" }),
        )
        .await?;
    for (section, items) in [
        (None, &["Bread", "Coffee beans"][..]),
        (
            Some(&sections[0]),
            &["Tomatoes", "Spinach", "Sweet potatoes"],
        ),
        (Some(&sections[1]), &["Oat milk", "Feta"]),
    ] {
        for name in items {
            sam.task(&groceries, name, json!({ "section_id": section }))
                .await?;
        }
    }
    let lemons = sam
        .task(&groceries, "Lemons", json!({ "section_id": sections[0] }))
        .await?;
    robin.complete(&lemons, None, -1, 17).await?;
    robin
        .post(
            &format!("/projects/{groceries}/links"),
            json!({
                "name": "Shopping list", "view": true, "add": true, "complete": true, "done": true,
            }),
        )
        .await?;
    Ok(())
}

/// A board, with tasks that wait for each other.
async fn trip(robin: &mut Person, sam: &mut Person) -> Result<()> {
    let look = json!({ "tint": "blue", "header": "mountains", "emoji": "🏔️" });
    let project =
        json!({ "name": "Trip to Norway", "color": "blue", "layout": "board", "look": look });
    let (trip, sections) = robin
        .project(project, &["Ideas", "To arrange", "Booked"])
        .await?;
    let (ideas, arrange, booked) = (&sections[0], &sections[1], &sections[2]);
    robin
        .post(
            &format!("/projects/{trip}/members"),
            json!({ "email": "sam@example.com" }),
        )
        .await?;

    robin
        .task(
            &trip,
            "Hike to the glacier",
            json!({ "section_id": ideas, "description": "About 5 hours, there and back" }),
        )
        .await?;
    sam.task(
        &trip,
        "Kayaking in the fjord",
        json!({ "section_id": ideas, "labels": ["phone"] }),
    )
    .await?;
    sam.task(
        &trip,
        "See the northern lights",
        json!({ "section_id": ideas }),
    )
    .await?;

    let dates = robin
        .task(
            &trip,
            "Agree on the dates",
            json!({
                "section_id": arrange, "due_date": day(0), "priority": 1, "assignee_id": robin.id,
            }),
        )
        .await?;
    sam.comment(&dates, "The second week of the month works for me", -1, 21)
        .await?;
    robin
        .task(
            &trip,
            "Book the cabin",
            json!({ "section_id": arrange, "waits_for": dates, "priority": 2 }),
        )
        .await?;
    let packing = robin
        .task(
            &trip,
            "Make a packing list",
            json!({
                "section_id": arrange, "due_date": day(12), "assignee_id": sam.id,
            }),
        )
        .await?;
    let clothes = sam
        .task(&trip, "Clothes", json!({ "parent_id": packing }))
        .await?;
    for name in ["Wool socks", "Rain jacket"] {
        sam.task(&trip, name, json!({ "parent_id": clothes }))
            .await?;
    }
    sam.task(
        &trip,
        "Camera and chargers",
        json!({ "parent_id": packing }),
    )
    .await?;
    robin.task(&trip, "Renew passport", json!({
        "section_id": arrange, "due_date": day(5), "due_time": "10:15", "priority": 2, "labels": ["errand"], "assignee_id": robin.id,
    })).await?;
    robin
        .task(
            &trip,
            "Ferry to the islands",
            json!({ "section_id": booked, "due_date": day(38), "due_time": "08:40" }),
        )
        .await?;
    robin
        .task(
            &trip,
            "Guided tour of the old town",
            json!({ "section_id": booked, "due_date": day(40), "due_time": "14:00" }),
        )
        .await?;
    Ok(())
}

/// Work with someone else.
async fn website(robin: &mut Person, alex: &mut Person) -> Result<()> {
    let project = json!({ "name": "Website", "color": "purple", "layout": "board" });
    let (website, sections) = robin
        .project(project, &["To do", "Doing", "Review"])
        .await?;
    robin
        .post(
            &format!("/projects/{website}/members"),
            json!({ "email": "alex@example.com" }),
        )
        .await?;
    let (todo, doing, review) = (&sections[0], &sections[1], &sections[2]);
    robin.task(&website, "Write the page about prices", json!({ "section_id": todo, "due_date": day(4), "labels": ["computer"], "assignee_id": robin.id })).await?;
    alex.task(
        &website,
        "Choose photos for the team page",
        json!({ "section_id": todo, "due_date": day(8) }),
    )
    .await?;
    alex.task(
        &website,
        "Check the contrast of all buttons",
        json!({ "section_id": todo, "priority": 3 }),
    )
    .await?;
    alex.task(
        &website,
        "New navigation for phones",
        json!({ "section_id": doing, "due_date": day(2), "priority": 2, "assignee_id": alex.id }),
    )
    .await?;
    robin.task(&website, "Move the blog to the new server", json!({ "section_id": doing, "due_date": day(1), "due_time": "13:00", "priority": 1, "assignee_id": robin.id, "labels": ["computer"] })).await?;
    let form = alex
        .task(
            &website,
            "Contact form",
            json!({ "section_id": review, "due_date": day(0), "assignee_id": robin.id }),
        )
        .await?;
    alex.comment(
        &form,
        "Ready to look at. Sending an empty message now shows what is missing.",
        -1,
        16,
    )
    .await?;
    Ok(())
}

/// What only Robin sees, with a history for the statistics.
async fn personal(robin: &mut Person) -> Result<()> {
    let look = json!({ "emoji": "📚" });
    let reading =
        json!({ "name": "Reading list", "color": "brown", "layout": "list", "look": look });
    let (reading, _) = robin.project(reading, &[]).await?;
    for name in [
        "The one about bread that everyone recommends",
        "Short stories for the train",
        "Field guide to garden birds",
    ] {
        robin.task(&reading, name, json!({})).await?;
    }
    let (moving, _) = robin
        .project(
            json!({ "name": "Moving house", "color": "gray", "layout": "list" }),
            &[],
        )
        .await?;
    robin
        .task(&moving, "Return the spare key", json!({}))
        .await?;
    robin
        .call(
            "PATCH",
            &format!("/projects/{moving}"),
            json!({ "archived": true }),
        )
        .await?;

    let state = robin.call("GET", "/state", Value::Null).await?;
    let projects = state["projects"].as_array().context("missing projects")?;
    let inbox = projects.iter().find(|project| project["is_inbox"] == true);
    let inbox = inbox
        .and_then(|inbox| inbox["id"].as_str())
        .context("missing inbox")?
        .to_owned();
    robin
        .task(
            &inbox,
            "Call the dentist",
            json!({ "due_date": day(0), "priority": 2, "labels": ["phone", "quick"] }),
        )
        .await?;
    robin
        .task(
            &inbox,
            "Birthday present for Alex",
            json!({ "due_date": day(9), "labels": ["errand"] }),
        )
        .await?;
    robin
        .task(&inbox, "Look up that song from the café", json!({}))
        .await?;
    let old = robin.task(&inbox, "Cancel the magazine", json!({})).await?;
    robin
        .call("DELETE", &format!("/tasks/{old}"), Value::Null)
        .await?;

    let home = projects.iter().find(|project| project["name"] == "Home");
    let home = home
        .and_then(|home| home["id"].as_str())
        .context("missing project")?
        .to_owned();
    const DONE: [&str; 9] = [
        "Do the laundry",
        "Answer emails",
        "Go for a run",
        "Fix the squeaky door",
        "Buy stamps",
        "Plan the week",
        "Clean the windows",
        "Back up the photos",
        "Call grandma",
    ];
    for days in 0..320_i64 {
        // Differs from day to day, but is always the same.
        let count = [2, 4, 1, 3, 5, 0, 3, 2, 6, 1, 4][days as usize % 11] - i64::from(days > 60);
        for i in 0..count {
            let name = DONE[((days * 5 + i * 2) % 9) as usize];
            let project = if (days + i) % 3 == 0 { &home } else { &inbox };
            let task = robin
                .task(project, name, json!({ "at": moment(-days - 1, 9) }))
                .await?;
            robin.complete(&task, None, -days, 9 + 2 * i as u32).await?;
        }
    }
    Ok(())
}

async fn extras(robin: &mut Person) -> Result<()> {
    let id = uuid::Uuid::now_v7();
    robin.call("PUT", &format!("/templates/{id}"), json!({
        "name": "Weekend away",
        "data": {
            "version": 1, "kind": "project", "color": "teal", "layout": "list", "look": { "emoji": "🧳" },
            "sections": ["Before", "Packing"],
            "tasks": [
                { "content": "Book a place to stay", "day": -14, "priority": 2, "section": 0 },
                { "content": "Ask someone to feed the cat", "day": -7, "section": 0 },
                { "content": "Check the weather", "day": -2, "section": 0 },
                { "content": "Toiletries", "day": -1, "section": 1 },
                { "content": "Chargers", "day": -1, "section": 1 },
            ],
        },
    })).await?;
    robin
        .post(
            "/me/walls",
            json!({ "name": "Kitchen", "theme": "auto", "clock": "auto" }),
        )
        .await?;
    robin
        .post(
            "/me/keys",
            json!({ "name": "Kitchen button", "access": "add" }),
        )
        .await?;
    // Off, as nothing listens there.
    let hook = json!({ "name": "Home Assistant", "url": "https://example.com/hook", "events": ["task.completed"] });
    let hook = robin.add("/me/webhooks", hook).await?;
    robin
        .call(
            "PATCH",
            &format!("/me/webhooks/{hook}"),
            json!({ "enabled": false }),
        )
        .await?;
    Ok(())
}
