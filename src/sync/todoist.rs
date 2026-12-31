//! Translates between our format and the API of another app, and talks to it. All
//! that is special about that app is here.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    Base, Failure, LARGE, MAX_ANSWER, clean_labels, format,
    format::{Answer, Of, TaskChange},
    new_uuid, shorten,
    there::{Command, MAX_REPLY, Problem, Reply, Written},
};
use crate::{
    App,
    auth::Settings,
    quickadd,
    recurrence::Rule,
    tasks::{self, clean_label},
};

pub const API: &str = "https://api.todoist.com/api/v1";

// What it tells. Anything can be missing, such as for what was deleted.

#[derive(Default, Deserialize)]
#[serde(default)]
struct Everything {
    sync_token: String,
    user: Option<User>,
    projects: Vec<RemoteProject>,
    sections: Vec<RemoteSection>,
    items: Vec<Item>,
    notes: Vec<Note>,
    collaborators: Vec<Collaborator>,
    collaborator_states: Vec<CollaboratorState>,
}

#[derive(Deserialize)]
struct User {
    id: String,
    full_name: Option<String>,
    email: Option<String>,
}

#[derive(Deserialize)]
struct Collaborator {
    id: String,
    full_name: Option<String>,
    email: Option<String>,
}

#[derive(Deserialize)]
struct CollaboratorState {
    project_id: String,
    user_id: String,
    state: Option<String>,
    is_deleted: Option<bool>,
}

#[derive(Deserialize)]
struct RemoteProject {
    id: String,
    name: Option<String>,
    color: Option<String>,
    view_style: Option<String>,
    child_order: Option<i64>,
    inbox_project: Option<bool>,
    is_deleted: Option<bool>,
    is_archived: Option<bool>,
}

#[derive(Deserialize)]
struct RemoteSection {
    id: String,
    project_id: Option<String>,
    name: Option<String>,
    section_order: Option<i64>,
    is_deleted: Option<bool>,
}

/// Something that is missing didn't change, unlike something that is null.
#[derive(Clone, Deserialize)]
struct Item {
    id: String,
    project_id: Option<String>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    section_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    parent_id: Option<Option<String>>,
    content: Option<String>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    description: Option<Option<String>>,
    priority: Option<i64>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    due: Option<Option<Due>>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    deadline: Option<Option<Deadline>>,
    labels: Option<Vec<String>>,
    child_order: Option<i64>,
    checked: Option<bool>,
    is_deleted: Option<bool>,
    added_at: Option<String>,
    completed_at: Option<String>,
    #[serde(default, deserialize_with = "tasks::nullable")]
    responsible_uid: Option<Option<String>>,
}

#[derive(Clone, Deserialize)]
struct Due {
    lang: Option<String>,
    date: Option<String>,
    string: Option<String>,
    is_recurring: Option<bool>,
}

#[derive(Clone, Deserialize)]
struct Deadline {
    date: Option<String>,
}

#[derive(Deserialize)]
struct Note {
    id: String,
    item_id: Option<String>,
    content: Option<String>,
    posted_at: Option<String>,
    is_deleted: Option<bool>,
}

/// What we need to remember about a task there to write it the way they do.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Extra {
    /// What we added to the description, as it isn't part of that there.
    notes: String,
    /// Labels and the text of a date exactly as they are there.
    raw_labels: Vec<String>,
    due_text: Option<String>,
    due_lang: Option<String>,
}

impl Extra {
    fn of(base: &Base) -> Self {
        serde_json::from_value(Value::Object(base.extra.clone())).unwrap_or_default()
    }

    fn into_map(self) -> format::Extra {
        match json!(self) {
            Value::Object(map) => map,
            _ => format::Extra::default(),
        }
    }
}

/// Ask what changed since then, or for everything.
pub async fn ask(
    app: &App,
    token: &str,
    cursor: Option<&str>,
    settings: &Settings,
) -> Result<Answer, Failure> {
    let types = r#"["user","projects","sections","items","notes","collaborators"]"#;
    let fail = |text: &str| Failure::Temporary(text.to_owned());
    let mut response = app
        .syncs
        .client
        .post(format!("{}/sync", app.config.sync_api))
        .bearer_auth(token)
        .form(&[
            ("sync_token", cursor.unwrap_or("*")),
            ("resource_types", types),
        ])
        .send()
        .await
        .map_err(|_| fail("The other app can't be reached"))?;
    let status = response.status().as_u16();
    if matches!(status, 401 | 403) {
        return Err(Failure::Refused);
    }
    let after = response.headers().get("retry-after");
    let after = after.and_then(|after| after.to_str().ok()?.parse::<i64>().ok());
    let mut body = Vec::new();
    let mut permit = None;
    while let Some(part) = response
        .chunk()
        .await
        .map_err(|_| fail("The connection to the other app was lost"))?
    {
        if body.len() + part.len() > MAX_ANSWER {
            return Err(fail("This account is too large"));
        }
        body.extend_from_slice(&part);
        if body.len() > LARGE && permit.is_none() {
            permit = app.syncs.large.clone().acquire_owned().await.ok();
        }
    }
    if status == 429 {
        let told = serde_json::from_slice::<Value>(&body).ok();
        let told = told.and_then(|told| told["error_extra"]["retry_after"].as_i64());
        return Err(Failure::Wait(after.or(told).unwrap_or(60).clamp(5, 3600)));
    }
    if status != 200 {
        return Err(fail(&format!("The other app gave an error ({status})")));
    }
    let answer: Everything = serde_json::from_slice(&body)
        .map_err(|_| fail("The other app gave an answer that wasn't understood"))?;
    if answer.sync_token.is_empty() {
        return Err(fail("The other app gave an answer that wasn't understood"));
    }
    Ok(Answer {
        _permit: permit,
        ..answer.translate(settings)
    })
}

impl Everything {
    fn translate(self, settings: &Settings) -> Answer {
        let projects = self.projects.into_iter().map(|project| Of {
            id: project.id,
            deleted: project.is_deleted == Some(true),
            set: format::Project {
                name: project.name,
                color: Some(color(project.color.as_deref()).to_owned()),
                layout: project.view_style,
                position: project.child_order,
                inbox: project.inbox_project,
                archived: project.is_archived,
                follows: None,
            },
        });
        let sections = self.sections.into_iter().map(|section| Of {
            id: section.id,
            deleted: section.is_deleted == Some(true),
            set: format::Section {
                name: section.name,
                project: section.project_id,
                position: section.section_order,
            },
        });
        let comments = self.notes.into_iter().map(|note| Of {
            id: note.id,
            deleted: note.is_deleted == Some(true),
            set: format::Comment {
                task: note.item_id,
                text: note.content,
                at: moment(note.posted_at.as_deref()),
            },
        });
        let people = self.collaborators.into_iter().map(|person| Of {
            id: person.id,
            deleted: false,
            set: format::Person {
                name: person.full_name,
                email: person.email,
            },
        });
        let members = self.collaborator_states.into_iter().map(|one| Of {
            id: format!("{} {}", one.project_id, one.user_id),
            deleted: one.is_deleted == Some(true)
                || one.state.is_some_and(|state| state != "active"),
            set: format::Member {
                project: Some(one.project_id),
                person: Some(one.user_id),
            },
        });
        Answer {
            cursor: self.sync_token,
            account: self.user.map(|user| format::Account {
                name: user.email.or(user.full_name).unwrap_or_default(),
                id: user.id,
            }),
            server: None,
            can_write: true,
            projects: projects.collect(),
            all_projects: false,
            sections: sections.collect(),
            tasks: self.items.iter().map(|item| item.read(settings)).collect(),
            comments: comments.collect(),
            people: people.collect(),
            members: members.collect(),
            _permit: None,
        }
    }
}

impl Item {
    fn read(&self, settings: &Settings) -> TaskChange {
        let mut notes = vec![];
        let mut extra = format::Extra::default();
        let mut set = format::Task::default();
        let (mut date, mut time, mut recurrence) = (None, None, None);
        if let Some(due) = self.due.iter().flatten().next() {
            let written = due.date.as_deref().unwrap_or_default();
            let local = if let Ok(at) = chrono::DateTime::parse_from_rfc3339(written) {
                Some((settings.local(at.to_utc()), true))
            } else if let Ok(at) = written.parse::<chrono::NaiveDateTime>() {
                Some((at, true))
            } else {
                let day = tasks::parse_date(written).ok();
                day.map(|day| (day.and_time(chrono::NaiveTime::MIN), false))
            };
            match local {
                Some((at, has_time)) => {
                    date = Some(at.format("%Y-%m-%d").to_string());
                    time = has_time.then(|| at.format("%H:%M").to_string());
                }
                None if !written.is_empty() => notes.push(format!("Date: {written}")),
                None => {}
            }
            if due.is_recurring == Some(true) {
                let text = due.string.as_deref().unwrap_or_default();
                let context = quickadd::Context {
                    today: local.map_or_else(|| settings.now(), |(at, _)| at).date(),
                    now: chrono::NaiveTime::MIN,
                    schedule: true,
                    priority: false,
                    wait: false,
                    flexible: false,
                    projects: vec![],
                    sections: vec![],
                    people: vec![],
                    project_id: String::new(),
                };
                recurrence = quickadd::parse(text, &context)
                    .recurrence
                    .filter(|_| date.is_some());
                if recurrence.is_none() {
                    notes.push(format!("Repeats: {text}"));
                }
            }
        }
        if let Some(date) = self
            .deadline
            .iter()
            .flatten()
            .find_map(|d| d.date.as_deref())
        {
            notes.push(format!("Deadline: {date}"));
        }
        let notes = notes.join("\n\n");
        let own = self.description.clone().flatten().unwrap_or_default();
        let description = with_notes(own.trim(), &notes);
        let notes = Value::from(notes);
        let mut if_new = None;
        // These are all part of the description.
        if self.description.is_some() && self.due.is_some() && self.deadline.is_some() {
            set.description = Some(description);
            extra.insert("notes".into(), notes);
        } else {
            let notes = [("notes".to_owned(), notes)];
            if_new = Some((description, notes.into_iter().collect()));
        }
        if let Some(due) = &self.due {
            (set.date, set.time, set.repeat) = (Some(date), Some(time), Some(recurrence));
            let due = due.as_ref();
            extra.insert(
                "due_text".into(),
                json!(due.and_then(|due| due.string.as_ref())),
            );
            extra.insert(
                "due_lang".into(),
                json!(due.and_then(|due| due.lang.as_ref())),
            );
        }
        if let Some(labels) = &self.labels {
            extra.insert("raw_labels".into(), json!(labels));
        }
        let name = self.content.as_deref();
        set.name = name.map(|name| name.strip_prefix("* ").unwrap_or(name).to_owned());
        // There, 4 is the most urgent.
        set.priority = self.priority.map(|priority| 5 - priority.clamp(1, 4));
        set.labels = self.labels.clone();
        set.project = self.project_id.clone().map(Some);
        set.section = self.section_id.clone();
        set.parent = self.parent_id.clone();
        set.assignee = self.responsible_uid.clone();
        set.done = self.checked;
        set.done_at = moment(self.completed_at.as_deref());
        set.created_at = moment(self.added_at.as_deref());
        set.position = self.child_order;
        TaskChange {
            id: self.id.clone(),
            deleted: self.is_deleted == Some(true),
            set,
            extra,
            if_new,
        }
    }
}

fn moment(text: Option<&str>) -> Option<i64> {
    let at = chrono::DateTime::parse_from_rfc3339(text?).ok()?;
    Some(at.timestamp_millis())
}

fn color(name: Option<&str>) -> &'static str {
    let name = name.unwrap_or_default();
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    // The same as in `import-data.ts`.
    match () {
        _ if has(&["red"]) => "red",
        _ if has(&["orange"]) => "orange",
        _ if has(&["yellow"]) => "yellow",
        _ if has(&["olive", "lime", "green"]) => "green",
        _ if has(&["mint", "teal", "turquoise"]) => "teal",
        _ if has(&["blue"]) => "blue",
        _ if has(&["grape", "violet", "lavender", "purple"]) => "purple",
        _ if has(&["magenta", "salmon", "pink"]) => "pink",
        _ => "gray",
    }
}

// What we send.

fn command(kind: &str, temp: Option<&str>, args: Value) -> Command {
    let id = new_uuid();
    let mut body = json!({ "type": kind, "uuid": id, "args": args });
    if let Some(temp) = temp {
        body["temp_id"] = temp.into();
    }
    Command { id, body }
}

pub fn add_project(temp: &str, name: &str, color: &str, layout: &str) -> Command {
    let color = match color {
        "purple" => "violet",
        "pink" => "magenta",
        "gray" => "charcoal",
        color => color,
    };
    let args = json!({ "name": name, "color": color, "view_style": layout });
    command("project_add", Some(temp), args)
}

pub fn add_section(temp: &str, name: &str, project: &str) -> Command {
    let args = json!({ "name": name, "project_id": project });
    command("section_add", Some(temp), args)
}

pub fn add_comment(temp: &str, task: &str, text: &str) -> Command {
    let args = json!({ "item_id": task, "content": text });
    command("note_add", Some(temp), args)
}

pub fn delete_task(id: &str) -> Command {
    command("item_delete", None, json!({ "id": id }))
}

/// Also changes the task to what we should hear back.
pub fn add_task(temp: &str, base: &mut Base) -> Command {
    let date = write_date(base, &Base::default(), &Extra::default());
    let labels: Vec<_> = base.labels.iter().cloned().collect();
    base.description = own_description(&base.description, "");
    let mut args = json!({
        "content": base.name, "description": base.description, "project_id": base.project,
        "priority": 5 - base.priority, "labels": labels,
    });
    if base.due_date.is_some() {
        args["due"] = date.value;
    }
    if let Some(parent) = &base.parent {
        args["parent_id"] = json!(parent);
    } else if let Some(section) = &base.section {
        args["section_id"] = json!(section);
    }
    if let Some(assignee) = &base.assignee {
        args["responsible_uid"] = json!(assignee);
    }
    base.echo = base.recurrence.is_some();
    base.recurrence = date.recurrence;
    base.extra = Extra {
        notes: String::new(),
        raw_labels: labels,
        due_text: date.text,
        due_lang: date.lang,
    }
    .into_map();
    command("item_add", Some(temp), args)
}

/// Change these fields, for which `base` has the new values already. That becomes
/// what we should hear back.
pub fn change_task(id: &str, set: &format::Task, before: &Base, base: &mut Base) -> Written {
    let mut extra = Extra::of(before);
    let mut commands = vec![];
    let mut lost_description = false;
    if set.done == Some(false) {
        commands.push(command("item_uncomplete", None, json!({ "id": id })));
    }

    let mut args = json!({ "id": id });
    if let Some(name) = &set.name {
        args["content"] = json!(name);
    }
    if let Some(description) = &set.description {
        let own = own_description(description, &extra.notes);
        lost_description = own.is_empty();
        args["description"] = json!(own);
        base.description = with_notes(&own, &extra.notes);
    }
    if let Some(priority) = set.priority {
        args["priority"] = json!(5 - priority);
    }
    if set.labels.is_some() {
        let stays = |label: &String| clean_label(label).map_or(true, |l| base.labels.contains(&l));
        let known = clean_labels(&extra.raw_labels);
        extra.raw_labels.retain(stays);
        extra
            .raw_labels
            .extend(base.labels.difference(&known).cloned());
        args["labels"] = json!(extra.raw_labels);
    }
    if let Some(assignee) = &set.assignee {
        args["responsible_uid"] = json!(assignee);
    }
    let mut once_done = None;
    if set.date.is_some() {
        let date = write_date(base, before, &extra);
        base.recurrence = date.recurrence;
        base.echo = base.recurrence.is_some();
        extra.due_text = date.text;
        extra.due_lang = date.lang;
        // Completed once, which should count there too.
        if set.last_done_at.is_some() && base.recurrence.is_some() && before.recurrence.is_some() {
            once_done = Some(date.value);
        } else {
            args["due"] = date.value;
        }
    }
    if args.as_object().is_some_and(|args| args.len() > 1) {
        commands.push(command("item_update", None, args));
    }
    if let Some(due) = once_done {
        let args = json!({ "id": id, "due": due, "is_forward": 1, "reset_subtasks": 0 });
        commands.push(command("item_update_date_complete", None, args));
    }

    if set.project.is_some() {
        let mut args = json!({ "id": id });
        match (&base.parent, &base.section) {
            (Some(parent), _) => args["parent_id"] = json!(parent),
            (None, Some(section)) => args["section_id"] = json!(section),
            (None, None) => args["project_id"] = json!(base.project),
        }
        commands.push(command("item_move", None, args));
    }

    if set.done == Some(true) {
        // The next one opens when it repeats there and we don't know how.
        commands.push(match repeats_there(&Extra::of(before)) {
            true => command("item_close", None, json!({ "id": id })),
            false => {
                let at = set.done_at.unwrap_or_else(crate::db::now);
                let at = chrono::DateTime::from_timestamp_millis(at).unwrap_or_default();
                let at = at.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
                let args = json!({ "id": id, "date_completed": at });
                command("item_complete", None, args)
            }
        });
    }
    base.extra = extra.into_map();
    Written {
        commands,
        lost_description,
    }
}

/// A date in the way they write it, along with what we should hear back.
struct Date {
    value: Value,
    recurrence: Option<String>,
    text: Option<String>,
    lang: Option<String>,
}

fn write_date(ours: &Base, base: &Base, extra: &Extra) -> Date {
    let none = Date {
        value: Value::Null,
        recurrence: None,
        text: None,
        lang: None,
    };
    let Some(day) = &ours.due_date else {
        return none;
    };
    let date = match &ours.due_time {
        Some(time) => format!("{day}T{time}:00"),
        None => day.clone(),
    };
    let same = ours.due_time == base.due_time;
    let theirs = extra.due_text.clone().filter(|_| same);
    let words = match &ours.recurrence {
        Some(rule) if ours.recurrence == base.recurrence && theirs.is_some() => {
            theirs.map(|text| (rule.clone(), text, extra.due_lang.clone()))
        }
        Some(rule) => tasks::parse_date(day).ok().and_then(|due| {
            let words = Rule::parse(rule)?.words(due, ours.due_time.as_deref())?;
            Some((rule.clone(), words, Some("en".to_owned())))
        }),
        None => None,
    };
    if let Some((rule, text, lang)) = words {
        return Date {
            value: json!({ "date": date, "string": text, "lang": lang.as_deref().unwrap_or("en"),
                "is_recurring": true }),
            recurrence: Some(rule),
            text: Some(text),
            lang,
        };
    }
    // It repeats there in a way that we don't know, which has to stay.
    if ours.recurrence.is_none()
        && repeats_there(extra)
        && let Some(text) = &extra.due_text
    {
        return Date {
            value: json!({ "date": date, "string": text,
                "lang": extra.due_lang.as_deref().unwrap_or("en"), "is_recurring": true }),
            recurrence: None,
            text: Some(text.clone()),
            lang: extra.due_lang.clone(),
        };
    }
    Date {
        value: json!({ "date": date }),
        ..none
    }
}

fn repeats_there(extra: &Extra) -> bool {
    extra.notes.contains("Repeats: ")
}

/// Without what we added to it when it came from there.
fn own_description(text: &str, notes: &str) -> String {
    let own = match notes {
        "" => text,
        notes => text.strip_suffix(notes).unwrap_or(text),
    };
    own.trim().chars().take(16_000).collect()
}

fn with_notes(own: &str, notes: &str) -> String {
    match (own, notes) {
        ("", notes) => notes.to_owned(),
        (own, "") => own.to_owned(),
        _ => format!("{own}\n\n{notes}"),
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Raw {
    sync_status: HashMap<String, Value>,
    temp_id_mapping: HashMap<String, String>,
}

pub async fn send(app: &App, token: &str, commands: &[Value]) -> Result<Reply, Failure> {
    let raw = post(app, token, commands).await?;
    let results = raw.sync_status.into_iter().map(|(id, result)| {
        let problem = (result.as_str() != Some("ok")).then(|| read_problem(&result));
        (id, problem)
    });
    Ok(Reply {
        results: results.collect(),
        ids: raw.temp_id_mapping,
    })
}

async fn post(app: &App, token: &str, commands: &[Value]) -> Result<Raw, Failure> {
    let fail = |text: &str| Failure::Temporary(text.to_owned());
    if commands.is_empty() {
        return Ok(Raw::default());
    }
    let mut response = app
        .syncs
        .client
        .post(format!("{}/sync", app.config.sync_api))
        .bearer_auth(token)
        .form(&[("commands", json!(commands).to_string())])
        .send()
        .await
        .map_err(|_| fail("The other app can't be reached"))?;
    let status = response.status().as_u16();
    if matches!(status, 401 | 403) {
        return Err(Failure::Refused);
    }
    let after = response.headers().get("retry-after");
    let after = after.and_then(|after| after.to_str().ok()?.parse::<i64>().ok());
    let mut body = Vec::new();
    while let Some(part) = response
        .chunk()
        .await
        .map_err(|_| fail("The connection to the other app was lost"))?
    {
        if body.len() + part.len() > MAX_REPLY {
            return Err(fail("The other app gave an answer that wasn't understood"));
        }
        body.extend_from_slice(&part);
    }
    let told = serde_json::from_slice::<Value>(&body).unwrap_or_default();
    match status {
        200 => {}
        429 => {
            let told = told["error_extra"]["retry_after"].as_i64();
            return Err(Failure::Wait(after.or(told).unwrap_or(60).clamp(5, 3600)));
        }
        // It would never accept this, so don't try it forever.
        400 | 404 | 413 | 422 => {
            let ids = commands
                .iter()
                .filter_map(|command| command["uuid"].as_str());
            return Ok(Raw {
                sync_status: ids.map(|id| (id.to_owned(), told.clone())).collect(),
                ..Raw::default()
            });
        }
        _ => return Err(fail(&format!("The other app gave an error ({status})"))),
    }
    // It may have done all of it, so this is asked again.
    if !told["sync_status"].is_object() {
        return Err(fail("The other app gave an answer that wasn't understood"));
    }
    serde_json::from_value(told)
        .map_err(|_| fail("The other app gave an answer that wasn't understood"))
}

fn read_problem(value: &Value) -> Problem {
    let status = value["http_code"].as_i64().unwrap_or(400);
    let tag = value["error_tag"].as_str().unwrap_or_default();
    Problem {
        text: shorten(value["error"].as_str().unwrap_or_default(), 200).unwrap_or_default(),
        is_gone: status == 404 || tag.ends_with("NOT_FOUND"),
        is_temporary: status == 429 || status >= 500,
    }
}
