//! What syncing works with, and what Wobbo servers send each other. Other apps have
//! a translator to and from this, such as `todoist.rs`.
//!
//! It's a list of changes, see `docs/sync-format.md`. Servers of different versions
//! have to understand each other, so what exists here can't change. Adding fields
//! and types is fine, as those that aren't known are skipped. Nothing follows from
//! something that is missing.

use std::collections::HashMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value, json};
use tokio::sync::OwnedSemaphorePermit;

pub const VERSION: i64 = 1;

/// What changed since the cursor of the request, or everything without one.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    pub version: i64,
    /// Where to go on the next time.
    pub cursor: String,
    /// Whose key it is.
    pub account: Account,
    /// An ID of the server itself.
    pub server: String,
    /// Whether the key can also change something.
    pub can_write: bool,
    pub changes: Vec<Change>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    /// What it's about, on the server that has it.
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Only what changed, or everything if it's new.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub set: Map<String, Value>,
    /// Nothing else ever deletes something.
    #[serde(skip_serializing_if = "is_false")]
    pub deleted: bool,
    /// Whether to add it, when this is sent. The ID is only used if it's free.
    #[serde(skip_serializing_if = "is_false")]
    pub new: bool,
    /// An ID of the change itself when it's sent, as doing it twice does nothing.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub change: String,
}

fn is_false(value: &bool) -> bool {
    !value
}

/// What to do, for `POST`.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Send {
    pub version: i64,
    pub changes: Vec<Change>,
}

/// How that went, by the ID of the change.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Sent {
    pub version: i64,
    pub results: HashMap<String, Done>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Done {
    /// The ID that something new got.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// It failed because it isn't there anymore.
    #[serde(skip_serializing_if = "is_false")]
    pub gone: bool,
}

/// The fields of each type. Those that are missing didn't change, unlike those that
/// are null.
macro_rules! fields {
    ($(#[$about:meta])* $name:ident { $($(#[$doc:meta])* $field:ident: $type:ty,)* }) => {
        $(#[$about])*
        #[derive(Clone, Debug, Default, Serialize, Deserialize)]
        #[serde(default)]
        pub struct $name {
            $(
                $(#[$doc])*
                #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "present")]
                pub $field: Option<$type>,
            )*
        }
    };
}

/// A field that is null counts as null when it can be, and as missing otherwise.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: DeserializeOwned,
{
    let value = Value::deserialize(deserializer)?;
    let is_null = value.is_null();
    match serde_json::from_value(value) {
        Ok(value) => Ok(Some(value)),
        Err(_) if is_null => Ok(None),
        Err(error) => Err(serde::de::Error::custom(error)),
    }
}

fields!(Project {
    name: String,
    color: String,
    /// 'list' or 'board'.
    layout: String,
    position: i64,
    inbox: bool,
    archived: bool,
    /// What it's synced with from there, to not go around in circles. Servers are in
    /// here by their ID.
    follows: Vec<String>,
});

fields!(Section {
    name: String,
    project: String,
    position: i64,
});

fields!(Task {
    name: String,
    description: String,
    /// From 1, the most urgent, to 4 for none.
    priority: i64,
    /// Such as `2027-01-31`.
    date: Option<String>,
    /// Such as `09:30`, on the clock of the user.
    time: Option<String>,
    /// A rule like `FREQ=WEEKLY`, see `recurrence.rs`.
    repeat: Option<String>,
    labels: Vec<String>,
    /// Nothing when it's somewhere that the key has no access to.
    project: Option<String>,
    section: Option<String>,
    parent: Option<String>,
    /// A person.
    assignee: Option<String>,
    done: bool,
    /// All moments are in milliseconds since 1970.
    done_at: i64,
    /// When one that repeats was completed, which then has its next date.
    last_done_at: i64,
    created_at: i64,
    position: i64,
});

fields!(Comment {
    task: String,
    text: String,
    at: i64,
});

fields!(Person {
    name: String,
    email: String,
});

fields!(
    /// Someone who has access to a project.
    Member {
        project: String,
        person: String,
    }
);

/// A change that was read.
#[derive(Clone, Debug, Default)]
pub struct Of<T> {
    pub id: String,
    pub deleted: bool,
    pub set: T,
}

/// Something that a translator needs to know about a task later.
pub type Extra = Map<String, Value>;

#[derive(Clone, Debug, Default)]
pub struct TaskChange {
    pub id: String,
    pub deleted: bool,
    pub set: Task,
    pub extra: Extra,
    /// The description and what belongs to it when it's new, for an answer that
    /// doesn't say enough to replace what is known.
    pub if_new: Option<(String, Extra)>,
}

/// Everything that an account tells.
#[derive(Default)]
pub struct Answer {
    pub cursor: String,
    pub account: Option<Account>,
    /// Another Wobbo server.
    pub server: Option<String>,
    pub can_write: bool,
    pub projects: Vec<Of<Project>>,
    /// Whether those are all that there are, so that others aren't there anymore.
    pub all_projects: bool,
    pub sections: Vec<Of<Section>>,
    pub tasks: Vec<TaskChange>,
    pub comments: Vec<Of<Comment>>,
    pub people: Vec<Of<Person>>,
    pub members: Vec<Of<Member>>,
    /// For as long as this takes much memory.
    pub _permit: Option<OwnedSemaphorePermit>,
}

impl Answer {
    pub fn is_empty(&self) -> bool {
        self.projects.is_empty()
            && self.sections.is_empty()
            && self.tasks.is_empty()
            && self.comments.is_empty()
            && self.people.is_empty()
            && self.members.is_empty()
    }

    /// Nothing at all when a part isn't understood, as what is known should be right.
    pub fn read(page: Page) -> Result<Self, serde_json::Error> {
        fn of<T: DeserializeOwned>(change: Change) -> Result<Of<T>, serde_json::Error> {
            Ok(Of {
                id: change.id,
                deleted: change.deleted,
                set: serde_json::from_value(Value::Object(change.set))?,
            })
        }
        let mut answer = Self {
            cursor: page.cursor,
            account: Some(page.account),
            server: Some(page.server),
            can_write: page.can_write,
            ..Self::default()
        };
        for change in page.changes {
            match change.kind.as_str() {
                "project" => answer.projects.push(of(change)?),
                "section" => answer.sections.push(of(change)?),
                "comment" => answer.comments.push(of(change)?),
                "person" => answer.people.push(of(change)?),
                "member" => answer.members.push(of(change)?),
                "task" => {
                    let Of { id, deleted, set } = of(change)?;
                    answer.tasks.push(TaskChange {
                        id,
                        deleted,
                        set,
                        ..TaskChange::default()
                    });
                }
                // From a newer version.
                _ => {}
            }
        }
        answer.all_projects = !answer.projects.is_empty();
        Ok(answer)
    }
}

impl Change {
    pub fn set(kind: &str, id: &str, set: impl Serialize) -> Self {
        let set = match json!(set) {
            Value::Object(set) => set,
            _ => Map::new(),
        };
        Self {
            id: id.to_owned(),
            kind: kind.to_owned(),
            set,
            ..Self::default()
        }
    }

    pub fn deleted(kind: &str, id: &str) -> Self {
        Self {
            deleted: true,
            ..Self::set(kind, id, Map::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_is_not_null() {
        let set = json!({ "name": "Rake", "date": null, "time": "09:30", "color": "new" });
        let task: Task = serde_json::from_value(set).unwrap();
        assert_eq!(task.date, Some(None));
        assert_eq!(task.time, Some(Some("09:30".into())));
        assert_eq!((task.repeat, task.priority), (None, None));
        // This can't be null.
        let task: Task = serde_json::from_value(json!({ "name": null })).unwrap();
        assert_eq!(task.name, None);
        assert!(serde_json::from_value::<Task>(json!({ "name": 5 })).is_err());
        let task = Task {
            date: Some(None),
            ..Task::default()
        };
        assert_eq!(json!(task), json!({ "date": null }));
    }

    #[test]
    fn skips_what_is_newer() {
        let page = json!({ "version": 1, "cursor": "c", "account": { "id": "a" }, "later": true,
            "changes": [
                { "id": "1", "type": "task", "set": { "name": "Rake", "smell": "nice" } },
                { "id": "2", "type": "file", "set": { "name": 5 } },
                { "id": "3", "type": "task", "deleted": true },
            ] });
        let answer = Answer::read(serde_json::from_value(page).unwrap()).unwrap();
        assert_eq!(answer.tasks.len(), 2);
        assert_eq!(answer.tasks[0].set.name.as_deref(), Some("Rake"));
        assert!(!answer.tasks[0].deleted && answer.tasks[1].deleted);
        assert!(!answer.all_projects);
    }
}
