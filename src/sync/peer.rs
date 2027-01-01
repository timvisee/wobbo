//! Talks to another Wobbo server, see `server.rs` for the other side.

use std::collections::HashMap;

use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json};

use super::{
    Base, Failure, LARGE, MAX_ANSWER, TIMEOUT,
    format::{Answer, Change, Comment, Page, Project, Section, Send, Sent, Task, VERSION},
    new_uuid, server, shorten,
    there::{Command, MAX_REPLY, Problem, Reply, Written},
};
use crate::{
    App,
    delivery::check_url,
    error::{Error, Result},
};

pub const PATH: &str = "/api/sync/v1/changes";
/// Tells whether there is a server that can sync.
pub const HELLO: &str = "/api/sync/v1";
/// Everything that a key has access to, in the format of an export.
pub const EXPORT: &str = "/api/sync/v1/export";
/// Projects, sections and people in one answer.
const MAX_PLACES: usize = 50_000;
const MAX_HELLO: usize = 16 * 1024;

pub struct Peer {
    pub address: String,
    /// Whether it can be on the network of this server.
    pub local: bool,
}

/// The address of a server, from what someone typed.
pub fn clean_address(text: &str, local: bool) -> Result<String> {
    let text = text.trim();
    let url = match text.contains("://") {
        true => text.to_owned(),
        false => format!("https://{text}"),
    };
    let url = check_url(&url, local)?;
    let mut url = reqwest::Url::parse(&url).map_err(|_| Error::bad("This isn't an address"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::bad(
            "The address can't have a name or password in it",
        ));
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

fn message(error: Error) -> String {
    match error {
        Error::Client(_, message) => message,
        Error::Internal(_) => "This address can't be used".into(),
    }
}

fn odd() -> Failure {
    Failure::Temporary("The other server gave an answer that wasn't understood".into())
}

fn command(change: Change) -> Command {
    let id = new_uuid();
    let change = Change {
        change: id.clone(),
        ..change
    };
    Command {
        id,
        body: serde_json::to_value(change).unwrap_or_default(),
    }
}

fn add(kind: &str, id: &str, set: impl serde::Serialize) -> Command {
    command(Change {
        new: true,
        ..Change::set(kind, id, set)
    })
}

#[derive(Deserialize)]
pub struct Hello {
    app: String,
    version: i64,
    available: bool,
    /// Whether it can export with a key, which older ones can't.
    #[serde(default)]
    exports: bool,
    pub name: Option<String>,
}

/// Whether nothing answers at an address at all, or what else is wrong.
enum Silence {
    Unreachable(String),
    Wrong(&'static str),
}

/// Find the other server, before asking for a key to sync with.
pub async fn find(app: &App, text: &str, local: bool) -> Result<(String, Hello)> {
    let (found, hello) = locate(app, text, local).await?;
    if hello.version > VERSION {
        return Err(Error::bad(
            "The other server is newer, update this one to sync with it",
        ));
    }
    if !hello.available {
        return Err(Error::bad(match hello.exports {
            true => "There is a Wobbo here, but an administrator turned off syncing on it",
            false => "There is a Wobbo here, but it's in maintenance. Try again later",
        }));
    }
    Ok((found, hello))
}

/// The same for a key to import with.
pub async fn find_export(app: &App, text: &str, local: bool) -> Result<(String, Hello)> {
    let (found, hello) = locate(app, text, local).await?;
    if !hello.exports {
        return Err(Error::bad(
            "There is a Wobbo here, but nothing can be imported from it right now. It may be in maintenance, or too old. You can also download an export there, and choose that file here",
        ));
    }
    Ok((found, hello))
}

/// Everything there that the key has access to.
pub async fn export(app: &App, address: &str, local: bool, token: &str) -> Result<Vec<u8>> {
    let address = clean_address(address, local)?;
    let client = app.webhooks.client(&address, local)?;
    let request = client.get(format!("{address}{EXPORT}"));
    let failed = |failure: Failure| {
        Error::bad(match failure {
            Failure::Refused => {
                "This key isn't accepted. It may have expired, or can only add tasks".into()
            }
            failure => failure.message(),
        })
    };
    let (body, _permit) = read(app, request, token, MAX_ANSWER)
        .await
        .map_err(failed)?;
    serde_json::from_slice::<IgnoredAny>(&body).map_err(|_| failed(odd()))?;
    Ok(body)
}

/// Without a protocol this prefers HTTPS.
async fn locate(app: &App, text: &str, local: bool) -> Result<(String, Hello)> {
    let address = clean_address(text, local)?;
    let mut answer = hello(app, &address, local).await;
    let mut found = address;
    if !text.contains("://")
        && matches!(answer, Err(Silence::Unreachable(_)))
        && let Ok(plain) = clean_address(&format!("http://{}", text.trim()), local)
        && let Ok(hello) = hello(app, &plain, local).await
    {
        answer = Ok(hello);
        found = plain;
    }
    let hello = answer.map_err(|silence| {
        Error::bad(match silence {
            Silence::Unreachable(why) => format!("{why}. Check the address"),
            Silence::Wrong(why) => why.to_owned(),
        })
    })?;
    Ok((found, hello))
}

async fn hello(app: &App, address: &str, local: bool) -> Result<Hello, Silence> {
    let nothing = Silence::Wrong("There is no Wobbo at this address, or it's too old");
    let client = app.webhooks.client(address, local);
    let client = client.map_err(|error| Silence::Unreachable(message(error)))?;
    let unreachable =
        |error: reqwest::Error| Silence::Unreachable(crate::delivery::describe(&error));
    let mut response = client
        .get(format!("{address}{HELLO}"))
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await
        .map_err(unreachable)?;
    if response.status().is_redirection() {
        return Err(Silence::Wrong(
            "This address leads somewhere else. Use the address that your browser shows",
        ));
    }
    if !response.status().is_success() {
        return Err(nothing);
    }
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await.map_err(unreachable)? {
        body.extend_from_slice(&part);
        if body.len() > MAX_HELLO {
            return Err(nothing);
        }
    }
    match serde_json::from_slice::<Hello>(&body) {
        Ok(hello) if hello.app == "wobbo" => Ok(hello),
        _ => Err(nothing),
    }
}

impl Peer {
    pub async fn ask(
        &self,
        app: &App,
        token: &str,
        cursor: Option<&str>,
    ) -> Result<Answer, Failure> {
        let client = app.webhooks.client(&self.address, self.local);
        let client = client.map_err(|error| Failure::Stopped(message(error)))?;
        let request = client
            .get(format!("{}{PATH}", self.address))
            .query(&[("cursor", cursor.unwrap_or_default())]);
        let (body, permit) = read(app, request, token, MAX_ANSWER).await?;
        let too_large = || Failure::Temporary("This account is too large".to_owned());
        if !crate::bulk::fits(&body) {
            return Err(too_large());
        }
        let page: Page = serde_json::from_slice(&body).map_err(|_| odd())?;
        if page.version > VERSION {
            let problem = "The other server is newer, update this one to sync with it";
            return Err(Failure::Stopped(problem.into()));
        }
        if page.version < 1 || page.cursor.is_empty() || page.account.id.is_empty() {
            return Err(odd());
        }
        let answer = Answer::read(page).map_err(|_| odd())?;
        // These are all done at once, while others wait.
        if answer.projects.len()
            + answer.sections.len()
            + answer.people.len()
            + answer.members.len()
            > MAX_PLACES
        {
            return Err(too_large());
        }
        Ok(Answer {
            _permit: permit,
            ..answer
        })
    }

    pub async fn send(&self, app: &App, token: &str, commands: &[Value]) -> Result<Reply, Failure> {
        let client = app.webhooks.client(&self.address, self.local);
        let client = client.map_err(|error| Failure::Stopped(message(error)))?;
        let changes: Vec<Change> = commands
            .iter()
            .filter_map(|command| serde_json::from_value(command.clone()).ok())
            .collect();
        let ids: Vec<(String, String)> = changes
            .iter()
            .filter(|change| change.new)
            .map(|change| (change.change.clone(), change.id.clone()))
            .collect();
        let version = VERSION;
        let request = client
            .post(format!("{}{PATH}", self.address))
            .header("content-type", "application/json")
            .body(json!(Send { version, changes }).to_string());
        let (body, _) = read(app, request, token, MAX_REPLY).await?;
        // It may have done all of it, so this is asked again.
        let sent: Sent = serde_json::from_slice(&body).map_err(|_| odd())?;
        if sent.version < 1 {
            return Err(odd());
        }
        let real = ids.into_iter().filter_map(|(change, id)| {
            let done = sent.results.get(&change)?;
            Some((id, done.id.clone()?))
        });
        let ids: HashMap<String, String> = real.collect();
        let results = sent.results.into_iter().map(|(id, done)| {
            let problem = done.error.map(|text| Problem {
                text: shorten(&text, 200).unwrap_or_default(),
                is_gone: done.gone,
                is_temporary: false,
            });
            (id, problem)
        });
        Ok(Reply {
            results: results.collect(),
            ids,
        })
    }

    pub fn add_project(id: &str, name: &str, color: &str, layout: &str) -> Command {
        let set = Project {
            name: Some(name.to_owned()),
            color: Some(color.to_owned()),
            layout: Some(layout.to_owned()),
            ..Project::default()
        };
        add("project", id, set)
    }

    pub fn add_section(id: &str, name: &str, project: &str) -> Command {
        let set = Section {
            name: Some(name.to_owned()),
            project: Some(project.to_owned()),
            position: None,
        };
        add("section", id, set)
    }

    pub fn add_comment(id: &str, task: &str, text: &str, at: i64) -> Command {
        let set = Comment {
            task: Some(task.to_owned()),
            text: Some(text.to_owned()),
            at: Some(at),
        };
        add("comment", id, set)
    }

    pub fn delete_task(id: &str) -> Command {
        command(Change::deleted("task", id))
    }

    pub fn add_task(id: &str, base: &Base, created_at: i64) -> Command {
        let set = Task {
            name: Some(base.name.clone()),
            description: Some(base.description.clone()),
            priority: Some(base.priority),
            date: Some(base.due_date.clone()),
            time: Some(base.due_time.clone()),
            repeat: Some(base.recurrence.clone()),
            labels: Some(base.labels.iter().cloned().collect()),
            project: Some(Some(base.project.clone())),
            section: Some(base.section.clone()),
            parent: Some(base.parent.clone()),
            assignee: Some(base.assignee.clone()),
            created_at: Some(created_at),
            ..Task::default()
        };
        add("task", id, set)
    }

    pub fn change_task(id: &str, set: &Task) -> Written {
        Written {
            commands: vec![command(Change::set("task", id, set))],
            lost_description: set.description.as_deref() == Some(""),
        }
    }
}

/// What to tell when the other server doesn't sync for now.
async fn why_closed(mut response: reqwest::Response) -> &'static str {
    let mut body = vec![];
    // Something else can answer too, with a page of its own.
    while let Ok(Some(part)) = response.chunk().await
        && body.len() < 1000
    {
        body.extend_from_slice(&part);
    }
    let answer: Value = serde_json::from_slice(&body).unwrap_or_default();
    match answer["error"].as_str() {
        Some(server::IN_MAINTENANCE) => {
            "The other server is in maintenance. Nothing gets lost, and syncing goes on by itself when it's open again"
        }
        Some(server::TURNED_OFF) => {
            "An administrator turned off syncing on the other server. It goes on by itself when it's turned on again"
        }
        _ => {
            "The other server isn't available right now, such as during an upgrade. Syncing goes on by itself when it's back"
        }
    }
}

type Body = (Vec<u8>, Option<tokio::sync::OwnedSemaphorePermit>);

async fn read(
    app: &App,
    request: reqwest::RequestBuilder,
    token: &str,
    max: usize,
) -> Result<Body, Failure> {
    let fail = |text: &str| Failure::Temporary(text.to_owned());
    let mut response = request
        .bearer_auth(token)
        .timeout(TIMEOUT)
        .send()
        .await
        .map_err(|error| Failure::Temporary(crate::delivery::describe(&error)))?;
    match response.status().as_u16() {
        200 => {}
        // The key can also be limited to adding tasks.
        401 | 403 => return Err(Failure::Refused),
        404 | 405 => {
            return Err(fail("There is no Wobbo at this address, or it's too old"));
        }
        300..=399 => {
            return Err(fail(
                "This address leads somewhere else. Use the address that your browser shows",
            ));
        }
        429 => {
            let after = response.headers().get("retry-after");
            let after = after.and_then(|after| after.to_str().ok()?.parse::<i64>().ok());
            return Err(Failure::Wait(after.unwrap_or(60).clamp(5, 3600)));
        }
        503 => return Err(fail(why_closed(response).await)),
        status => {
            return Err(Failure::Temporary(format!(
                "The other server gave an error ({status})"
            )));
        }
    }
    let mut body = Vec::new();
    let mut permit = None;
    while let Some(part) = response
        .chunk()
        .await
        .map_err(|_| fail("The connection to the other server was lost"))?
    {
        if body.len() + part.len() > max {
            return Err(fail("This account is too large"));
        }
        body.extend_from_slice(&part);
        if body.len() > LARGE && permit.is_none() {
            permit = app.syncs.large.clone().acquire_owned().await.ok();
        }
    }
    Ok((body, permit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let clean = |text| clean_address(text, false).ok();
        assert_eq!(
            clean("wobbo.example.com"),
            Some("https://wobbo.example.com".into())
        );
        let long = clean(" https://example.com:8443/tasks/?a=b#c ");
        assert_eq!(long, Some("https://example.com:8443/tasks".into()));
        assert_eq!(clean("ftp://example.com"), None);
        assert_eq!(clean("http://127.0.0.1:8080"), None);
        assert_eq!(clean("https://anna:secret@example.com"), None);
        let local = clean_address("http://127.0.0.1:8080", true).ok();
        assert_eq!(local, Some("http://127.0.0.1:8080".into()));
    }
}
