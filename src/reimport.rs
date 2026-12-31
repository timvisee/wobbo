//! Importing the same again can also bring changes along, and tasks that moved
//! to another project. What someone changed here stays, unless it changed in the
//! other app too since the last import.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use crate::{
    auth::hex,
    db::Conn,
    error::{Error, Result},
    tasks::{self, Task, TaskInput, clean_label},
};

/// What is compared, in the order of `There::seen`.
#[derive(Clone, Copy, PartialEq)]
pub enum Field {
    Name,
    Description,
    Priority,
    Schedule,
    Labels,
    Place,
}
const FIELDS: [Field; 6] = [
    Field::Name,
    Field::Description,
    Field::Priority,
    Field::Schedule,
    Field::Labels,
    Field::Place,
];

/// A field that wasn't there.
const UNKNOWN: &str = "-";

/// A task as it is in the other app.
pub struct There {
    name: String,
    description: String,
    priority: Option<i64>,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<String>,
    labels: Option<Vec<String>>,
    /// The source of what it is part of.
    above: Option<String>,
    pub section: Option<String>,
}

impl There {
    pub fn new(task: &TaskInput, above: Option<String>, section: Option<&String>) -> Self {
        let due_date = task.due_date.clone().flatten();
        // These mean nothing without a date.
        let with_date = |value: &Option<Option<String>>| {
            let value = value.clone().flatten();
            value.filter(|_| due_date.is_some())
        };
        let text = |text: &Option<String>| text.as_deref().unwrap_or_default().trim().to_owned();
        let labels = task.labels.as_ref().map(|labels| {
            let mut labels: Vec<_> = labels.iter().filter_map(|l| clean_label(l).ok()).collect();
            labels.sort();
            labels
        });
        Self {
            name: text(&task.content),
            description: text(&task.description).replace('\0', ""),
            priority: task.priority,
            due_time: with_date(&task.due_time),
            recurrence: with_date(&task.recurrence),
            due_date,
            labels,
            section: section
                .filter(|_| above.is_none())
                .map(|name| name.trim().to_owned()),
            above,
        }
    }

    /// Short codes for the fields, to notice when one changes. Those in `skip`
    /// stay as they were `before`.
    pub fn seen(&self, before: Option<&str>, skip: &[Field]) -> String {
        let before: Vec<_> = before.unwrap_or_default().split(' ').collect();
        let codes = FIELDS.iter().enumerate().map(|(index, field)| {
            if skip.contains(field) {
                return before.get(index).unwrap_or(&UNKNOWN).to_string();
            }
            let value = match field {
                Field::Name => format!("{:?}", self.name),
                Field::Description => format!("{:?}", self.description),
                Field::Priority => format!("{:?}", self.priority),
                Field::Schedule => {
                    format!("{:?}", (&self.due_date, &self.due_time, &self.recurrence))
                }
                Field::Labels => format!("{:?}", self.labels),
                Field::Place => format!("{:?}", (&self.above, &self.section)),
            };
            hex(&Sha256::digest(value))[..12].to_owned()
        });
        codes.collect::<Vec<_>>().join(" ")
    }

    /// Whether it is somewhere else than before.
    pub fn has_new_place(&self, before: Option<&str>) -> bool {
        let before = before.and_then(|seen| seen.split(' ').next_back());
        before != self.seen(None, &[]).split(' ').next_back()
    }

    /// What can't be compared, as the file doesn't tell.
    fn missing(&self) -> Vec<Field> {
        let missing = [
            self.priority.is_none().then_some(Field::Priority),
            self.labels.is_none().then_some(Field::Labels),
        ];
        missing.into_iter().flatten().collect()
    }

    /// After taking everything over, apart from the place if that isn't known.
    pub fn seen_now(&self, before: Option<&str>, has_place: bool) -> String {
        let mut skip = self.missing();
        skip.extend((!has_place).then_some(Field::Place));
        self.seen(before, &skip)
    }
}

/// Everything in a project, to compare with.
pub struct Here {
    tasks: HashMap<String, Task>,
    sections: HashMap<String, String>,
    /// What people changed about tasks, for those from before `seen` was kept.
    touched: HashMap<String, HashSet<String>>,
}

impl Here {
    pub async fn load(conn: &mut Conn, user_id: &str, project_id: &str) -> Result<Self> {
        let tasks = tasks::load_project(conn, user_id, project_id).await?;
        let sections: Vec<(String, String)> =
            sqlx::query_as("SELECT id, name FROM sections WHERE project_id = $1")
                .bind(project_id)
                .fetch_all(&mut *conn)
                .await?;
        let mut here = Self {
            tasks: tasks.into_iter().map(|t| (t.id.clone(), t)).collect(),
            sections: sections.into_iter().collect(),
            touched: HashMap::new(),
        };
        here.load_touched(conn, "t.project_id = $1", project_id)
            .await?;
        Ok(here)
    }

    /// Something that wasn't in the project before.
    pub async fn add(&mut self, conn: &mut Conn, task: Task) -> Result<()> {
        self.load_touched(conn, "t.id = $1", &task.id).await?;
        self.tasks.insert(task.id.clone(), task);
        Ok(())
    }

    async fn load_touched(
        &mut self,
        conn: &mut Conn,
        condition: &'static str,
        arg: &str,
    ) -> Result<()> {
        let rows: Vec<(String, String, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT a.task_id, a.kind, a.changes FROM activity a JOIN tasks t ON t.id = a.task_id
             WHERE {condition} AND a.kind IN ('changed', 'completed')"
        )))
        .bind(arg)
        .fetch_all(conn)
        .await?;
        for (id, kind, changes) in rows {
            let touched = self.touched.entry(id).or_default();
            let changes: Map<String, Value> = serde_json::from_str(&changes).unwrap_or_default();
            touched.extend(changes.into_iter().map(|(name, _)| name));
            // A repeating task has another date then.
            if kind == "completed" {
                touched.insert("due".to_owned());
            }
        }
        Ok(())
    }

    /// What to take over for a task. `parent` is what it has to be part of here,
    /// or nothing when that isn't known.
    pub fn compare(
        &self,
        id: &str,
        there: &There,
        parent: Option<Option<&str>>,
        seen: Option<&str>,
    ) -> Vec<Field> {
        let Some(task) = self.tasks.get(id) else {
            return vec![];
        };
        let before: Vec<_> = seen.unwrap_or_default().split(' ').collect();
        let now = there.seen(None, &[]);
        let missing = there.missing();
        let changed = |(field, now): (&Field, &str), before: Option<&&str>| {
            // It isn't known what it was, so only when nobody changed it here.
            let known = before.filter(|code| !code.is_empty() && **code != UNKNOWN);
            if known == Some(&now) || missing.contains(field) {
                return false;
            }
            let guess = known.is_none();
            let touched =
                |name: &str| guess && self.touched.get(id).is_some_and(|t| t.contains(name));
            match field {
                Field::Name => !touched("content") && there.name != task.content,
                Field::Description => {
                    !touched("description")
                        && there.description != task.description
                        && !(guess && there.description.is_empty())
                }
                Field::Priority => {
                    !touched("priority") && there.priority.is_some_and(|p| p != task.priority)
                }
                Field::Schedule => {
                    !touched("due")
                        && (&there.due_date, &there.due_time, &there.recurrence)
                            != (&task.due_date, &task.due_time, &task.recurrence)
                        && !(guess && there.due_date.is_none())
                }
                // Those that someone added here stay.
                Field::Labels => !touched("labels") && !self.new_labels(there, task).is_empty(),
                Field::Place => {
                    let Some(parent) = parent else {
                        return false;
                    };
                    let section = task
                        .section_id
                        .as_ref()
                        .and_then(|id| self.sections.get(id));
                    !touched("section")
                        && !touched("parent")
                        && (parent != task.parent_id.as_deref()
                            || (parent.is_none() && there.section.as_ref() != section))
                        && !(guess && parent.is_none() && there.section.is_none())
                }
            }
        };
        let fields = FIELDS.iter().zip(now.split(' ')).enumerate();
        fields
            .filter(|(index, field)| changed(*field, before.get(*index)))
            .map(|(_, (field, _))| *field)
            .collect()
    }

    fn new_labels(&self, there: &There, task: &Task) -> Vec<String> {
        let has = |label: &String| task.labels.iter().any(|l| l.eq_ignore_ascii_case(label));
        let labels = there.labels.iter().flatten();
        labels.filter(|label| !has(label)).cloned().collect()
    }

    /// Take over fields. The section is only used when it isn't part of something.
    pub async fn update(
        &mut self,
        conn: &mut Conn,
        user_id: &str,
        id: &str,
        there: &There,
        mut fields: Vec<Field>,
        (parent_id, section_id): (Option<&str>, Option<String>),
    ) -> Result<()> {
        let Some(before) = self.tasks.get(id).cloned() else {
            return Ok(());
        };
        while !fields.is_empty() {
            let mut input = TaskInput::default();
            for field in &fields {
                match field {
                    Field::Name => input.content = Some(there.name.clone()),
                    Field::Description => input.description = Some(there.description.clone()),
                    Field::Priority => input.priority = there.priority,
                    Field::Schedule => {
                        input.due_date = Some(there.due_date.clone());
                        input.due_time = Some(there.due_time.clone());
                        input.recurrence = Some(there.recurrence.clone());
                    }
                    Field::Labels => {
                        let mut labels = before.labels.clone();
                        labels.extend(self.new_labels(there, &before));
                        input.labels = Some(labels.into_iter().take(100).collect());
                    }
                    Field::Place => {
                        input.parent_id = Some(parent_id.map(str::to_owned));
                        if parent_id.is_none() {
                            input.section_id = Some(section_id.clone());
                        }
                    }
                }
            }
            let mut task = before.clone();
            match input.apply(conn, user_id, &mut task).await {
                Ok(()) => {
                    tasks::save(conn, &task).await?;
                    if task.completed_at.is_none() && fields.contains(&Field::Place) {
                        tasks::reopen_above(conn, id).await?;
                    }
                    self.tasks.insert(id.to_owned(), task);
                    break;
                }
                // Such as more levels than are possible. The rest may still be fine.
                Err(Error::Client(..)) => {
                    fields.pop();
                }
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

/// Something that was imported into another project before.
pub struct Elsewhere {
    pub project_id: String,
    pub task_id: String,
    /// The project that the task is in now, if it still exists.
    pub now_in: Option<String>,
    pub seen: Option<String>,
    pub done: bool,
}

/// Shorter ones are likely just a number, which another file can have too.
const MIN_ID: usize = 8;

/// Whether an ID is only used for one task, whatever project that is in.
pub fn is_unique(source: &str) -> bool {
    source
        .strip_prefix("id:")
        .is_some_and(|id| id.len() >= MIN_ID)
}

/// Everything that the user imported before, by source.
pub async fn load_elsewhere(
    conn: &mut Conn,
    user_id: &str,
) -> Result<HashMap<String, Vec<Elsewhere>>> {
    type Row = (String, String, String, Option<String>, Option<String>, i64);
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT i.source, i.project_id, i.task_id, t.project_id, i.seen, i.done
         FROM imported_tasks i
         JOIN project_members m ON m.project_id = i.project_id AND m.user_id = $1
         LEFT JOIN tasks t ON t.id = i.task_id
         WHERE i.project_id IN (SELECT project_id FROM imports WHERE user_id = $1)",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let mut found: HashMap<String, Vec<Elsewhere>> = HashMap::new();
    for (source, project_id, task_id, now_in, seen, done) in rows {
        if is_unique(&source) {
            found.entry(source).or_default().push(Elsewhere {
                project_id,
                task_id,
                now_in,
                seen,
                done: done != 0,
            });
        }
    }
    Ok(found)
}
