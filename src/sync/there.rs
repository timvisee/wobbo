//! Sends changes to the other app. Every task has what it was here when both were
//! the same, and only what changed since is sent.
//!
//! What we send is stored first. After a timeout or crash the same is sent again,
//! which does nothing if it already arrived, as every command has an ID.
//!
//! What gets deleted there can't come back. So that takes a setting, a task that is
//! in our trash for a while, and the same limits as for changes that come here.

use super::*;
use crate::recurrence::Rule;

/// How long to wait after a change, as more may follow.
const SOON_MS: i64 = 3000;
/// How long someone has to undo deleting something.
const UNDO_MS: i64 = 10 * 60_000;
/// They take up to 100 commands at once. A task can need a few.
const MAX_COMMANDS: usize = 80;
/// Comments to send at once with a task.
const MAX_NOTES: i64 = 10;
/// Tasks to look at in one transaction.
const AT_ONCE: i64 = 200;
/// How often to go on before looking for changes there again.
const ROUNDS: usize = 10;
const MAX_REPLY: usize = 4 * 1024 * 1024;

/// A task as it is here.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Ours {
    name: String,
    description: String,
    priority: i64,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<String>,
    labels: BTreeSet<String>,
    project: String,
    section: Option<String>,
    parent: Option<String>,
    done: bool,
    done_at: Option<i64>,
}

impl From<&Task> for Ours {
    fn from(task: &Task) -> Self {
        Self {
            name: task.content.clone(),
            description: task.description.clone(),
            priority: task.priority,
            due_date: task.due_date.clone(),
            due_time: task.due_time.clone(),
            recurrence: task.recurrence.clone(),
            labels: task.labels.clone(),
            project: task.project_id.clone(),
            section: task.section_id.clone(),
            parent: task.parent_id.clone(),
            done: task.completed_at.is_some(),
            done_at: task.last_done_at,
        }
    }
}

impl Ours {
    fn schedule(&self) -> (&Option<String>, &Option<String>, &Option<String>) {
        (&self.due_date, &self.due_time, &self.recurrence)
    }

    /// Where it is, without what follows from its parent.
    fn has_moved(&self, before: &Self) -> bool {
        match (&self.parent, &before.parent) {
            (None, None) => (&self.project, &self.section) != (&before.project, &before.section),
            (now, before) => now != before,
        }
    }

    /// Changes that came from there don't have to be sent.
    fn absorb(&mut self, before: &Self, after: &Self) {
        macro_rules! take {
            ($($field:ident),*) => {
                $(if before.$field != after.$field {
                    self.$field = after.$field.clone();
                })*
            };
        }
        take!(
            name,
            description,
            priority,
            due_date,
            due_time,
            recurrence,
            project,
            section,
            parent,
            done,
            done_at
        );
        for label in before.labels.difference(&after.labels) {
            self.labels.remove(label);
        }
        self.labels
            .extend(after.labels.difference(&before.labels).cloned());
    }
}

/// How much was sent lately, to ask first if it's a lot.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Sent {
    since: i64,
    toll: Toll,
    /// What the user said is fine on this day.
    allowed: Toll,
    pub asked: Option<Toll>,
}

impl Sent {
    pub fn read(sync: &Sync) -> Self {
        let text = sync.sent.as_deref().unwrap_or_default();
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn allow(&mut self) {
        let asked = self.asked.take().unwrap_or_default();
        self.allowed = self.allowed.plus(&asked);
        // Otherwise it's forgotten soon, if this day is almost over.
        self.since = now();
    }

    fn is_too_much(&self, more: &Toll, all: usize) -> bool {
        let sum = self.toll.plus(more);
        let left = Toll {
            added: sum.added.saturating_sub(self.allowed.added),
            deleted: sum.deleted.saturating_sub(self.allowed.deleted),
            completed: sum.completed.saturating_sub(self.allowed.completed),
            overwritten: sum.overwritten.saturating_sub(self.allowed.overwritten),
        };
        left.is_too_much(all)
    }
}

/// What to remember when the other app did what we asked.
#[derive(Clone, Serialize, Deserialize)]
struct Effect {
    /// The commands for this.
    ids: Vec<String>,
    name: String,
    /// The task here that this is about.
    task_id: Option<String>,
    what: What,
}

/// IDs there can be one that we made up for something that is new.
#[derive(Clone, Serialize, Deserialize)]
enum What {
    Project {
        id: String,
        temp: String,
    },
    Section {
        id: String,
        temp: String,
    },
    Add {
        temp: String,
        base: Base,
        seen: Ours,
    },
    Change {
        remote: String,
        base: Base,
        seen: Ours,
    },
    Note {
        id: String,
        temp: String,
        text: String,
    },
    Delete {
        remote: String,
        ids: Vec<String>,
    },
}

#[derive(Default, Serialize, Deserialize)]
struct Sending {
    commands: Vec<Value>,
    effects: Vec<Effect>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Reply {
    sync_status: HashMap<String, Value>,
    temp_id_mapping: HashMap<String, String>,
}

/// Remember which tasks changed for those who sync them, except by this sync itself.
/// This is part of every transaction that changes tasks.
pub async fn queue(conn: &mut Conn, by: Option<&str>) -> Result<()> {
    let at = now() + SOON_MS;
    for from in [
        "JOIN sync_tasks t ON t.task_id = c.task_id JOIN account_syncs s ON s.id = t.sync_id
         WHERE",
        "JOIN tasks t ON t.id = c.task_id
         JOIN sync_projects p ON p.project_id = t.project_id AND p.included = 1
         JOIN account_syncs s ON s.id = p.sync_id WHERE",
    ] {
        let sql = format!(
            "INSERT INTO sync_queue (sync_id, task_id, at, first)
             SELECT DISTINCT s.id, c.task_id, $1, 0 FROM task_changes c {from}
                s.direction <> 'here' AND s.id <> $2
             ON CONFLICT (sync_id, task_id) DO NOTHING"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(at)
            .bind(by.unwrap_or_default())
            .execute(&mut *conn)
            .await?;
    }
    sqlx::query(
        "UPDATE account_syncs SET next_at = $1 WHERE next_at > $1 AND state = 'on' AND failures = 0
            AND id IN (SELECT sync_id FROM sync_queue WHERE at = $1)",
    )
    .bind(at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Someone may want this project there too, see `add_new`.
pub async fn project_added(conn: &mut Conn, owner_id: &str) -> Result<()> {
    sqlx::query(
        "UPDATE account_syncs SET next_at = $1 WHERE user_id = $2 AND next_at > $1
            AND new_there > 0 AND state = 'on' AND failures = 0",
    )
    .bind(now() + SOON_MS)
    .bind(owner_id)
    .execute(conn)
    .await?;
    Ok(())
}

/// When more people sync the same project `p`, only the first one sends.
const IS_FIRST: &str = "NOT EXISTS
    (SELECT 1 FROM sync_projects e JOIN account_syncs s ON s.id = e.sync_id
     WHERE e.project_id = p.project_id AND e.included = 1 AND s.direction <> 'here'
        AND s.id < p.sync_id)";

/// Projects that this user created since they asked to add those there. Not ones that
/// came from there, also with an import.
async fn new_projects(conn: &mut Conn, sync: &Sync) -> Result<Vec<String>> {
    if sync.new_there == 0 {
        return Ok(vec![]);
    }
    let ids = sqlx::query_scalar(
        "SELECT p.id FROM projects p
         WHERE p.owner_id = $1 AND p.created_at >= $2 AND p.is_inbox = 0 AND p.archived = 0
            AND p.id NOT IN (SELECT project_id FROM sync_projects
                WHERE sync_id = $3 AND project_id IS NOT NULL)
            AND NOT EXISTS (SELECT 1 FROM imports i
                WHERE i.project_id = p.id AND i.user_id = $1 AND i.key LIKE 'csv:%')
         ORDER BY p.created_at, p.id",
    )
    .bind(&sync.user_id)
    .bind(sync.new_there)
    .bind(&sync.id)
    .fetch_all(conn)
    .await?;
    Ok(ids)
}

/// Whether there are projects to add there, also when they have no tasks yet.
async fn has_projects(conn: &mut Conn, sync: &Sync) -> Result<bool> {
    let sql = format!(
        "SELECT p.remote_id FROM sync_projects p
         JOIN project_members m ON m.project_id = p.project_id AND m.user_id = $2
         WHERE p.sync_id = $1 AND p.included = 1 AND p.remote_id LIKE 'new:%' AND {IS_FIRST}
         LIMIT 1"
    );
    let found: Option<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(&sync.id)
        .bind(&sync.user_id)
        .fetch_optional(conn)
        .await?;
    Ok(found.is_some())
}

pub(super) async fn has_queue(app: &App, sync: &Sync) -> Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT at FROM sync_queue WHERE sync_id = $1 AND at <= $2 LIMIT 1")
            .bind(&sync.id)
            .bind(now())
            .fetch_optional(&app.db)
            .await?;
    if found.is_some() {
        return Ok(true);
    }
    let mut conn = app.db.acquire().await?;
    Ok(has_projects(&mut conn, sync).await? || !new_projects(&mut conn, sync).await?.is_empty())
}

/// Start to compare from here on, after the direction changed.
pub(super) async fn forget(conn: &mut Conn, sync_id: &str) -> Result<()> {
    for sql in [
        "UPDATE sync_tasks SET seen = NULL WHERE sync_id = $1",
        "DELETE FROM sync_queue WHERE sync_id = $1",
        "UPDATE account_syncs SET sent = NULL WHERE id = $1",
    ] {
        sqlx::query(sql).bind(sync_id).execute(&mut *conn).await?;
    }
    Ok(())
}

/// These projects are only here, and get added there.
pub(super) async fn choose(
    conn: &mut Conn,
    user_id: &str,
    sync_id: &str,
    ids: &BTreeSet<String>,
) -> Result<()> {
    sqlx::query("DELETE FROM sync_projects WHERE sync_id = $1 AND remote_id LIKE 'new:%'")
        .bind(sync_id)
        .execute(&mut *conn)
        .await?;
    for id in ids {
        projects::require_member(conn, user_id, id).await?;
        add_project(conn, sync_id, id).await?;
    }
    Ok(())
}

async fn add_project(conn: &mut Conn, sync_id: &str, id: &str) -> Result<()> {
    sqlx::query(
        "INSERT INTO sync_projects (sync_id, remote_id, included, made, project_id, name)
             SELECT $1, $2, 1, 1, p.id, p.name FROM projects p WHERE p.id = $3 AND NOT EXISTS
                (SELECT 1 FROM sync_projects o WHERE o.sync_id = $1 AND o.project_id = $3)
             ON CONFLICT (sync_id, remote_id) DO NOTHING",
    )
    .bind(sync_id)
    .bind(format!("new:{id}"))
    .bind(id)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "INSERT INTO sync_queue (sync_id, task_id, at, first)
             SELECT $1, t.id, $2, 1 FROM tasks t WHERE t.project_id = $3 AND t.completed_at IS NULL
             ON CONFLICT (sync_id, task_id) DO NOTHING",
    )
    .bind(sync_id)
    .bind(now())
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Projects of this user without one there.
pub(super) async fn only_here(
    conn: &mut Conn,
    user_id: &str,
    there: &[RemoteProject],
) -> Result<Vec<Value>> {
    let mut linked: HashSet<String> = HashSet::new();
    for project in there {
        linked.extend(imported_to(conn, user_id, &format!("csv:{}", project.id)).await?);
    }
    linked.insert(projects::inbox_id(conn, user_id).await?);
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT p.id, p.name, (SELECT COUNT(*) FROM tasks t
            WHERE t.project_id = p.id AND t.completed_at IS NULL)
         FROM projects p JOIN project_members m ON m.project_id = p.id
         WHERE m.user_id = $1 AND p.archived = 0 ORDER BY p.name, p.id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    let rows = rows.into_iter().filter(|(id, ..)| !linked.contains(id));
    Ok(rows
        .map(|(id, name, tasks)| json!({ "id": id, "name": name, "tasks": tasks }))
        .collect())
}

impl Apply<'_> {
    /// Remember how a task is here now, as both are the same.
    pub(super) async fn look_here(
        &self,
        conn: &mut Conn,
        remote_id: &str,
        task_id: &str,
    ) -> Result<()> {
        if !self.sync.is_there() {
            return Ok(());
        }
        let Ok(task) = tasks::find(conn, &self.sync.user_id, task_id).await else {
            return Ok(());
        };
        set_seen(conn, &self.sync.id, remote_id, &Ours::from(&task)).await
    }

    /// Something changed here because it did there. What someone else changed here
    /// still has to be sent.
    pub(super) async fn absorb(
        &self,
        conn: &mut Conn,
        remote_id: &str,
        task_id: &str,
        before: Ours,
        goes_on: bool,
    ) -> Result<()> {
        let seen: Option<String> =
            sqlx::query_scalar("SELECT seen FROM sync_tasks WHERE sync_id = $1 AND remote_id = $2")
                .bind(&self.sync.id)
                .bind(remote_id)
                .fetch_optional(&mut *conn)
                .await?
                .flatten();
        // It's looked at for the first time later.
        let Some(mut seen) = seen.and_then(|seen| serde_json::from_str::<Ours>(&seen).ok()) else {
            return Ok(());
        };
        if goes_on {
            // It has to open again there, with the next date.
            seen.done = true;
            requeue(conn, &self.sync.id, task_id, now()).await?;
        } else {
            let Ok(task) = tasks::find(conn, &self.sync.user_id, task_id).await else {
                return Ok(());
            };
            seen.absorb(&before, &Ours::from(&task));
        }
        set_seen(conn, &self.sync.id, remote_id, &seen).await
    }

    /// Remember how something is there, without changing anything here.
    pub(super) async fn follow(
        &self,
        conn: &mut Conn,
        item: &Item,
        there: &Base,
        known: Option<&(String, Base)>,
    ) -> Result<()> {
        if let Some((id, _)) = known {
            return self.remember(conn, &item.id, id, there).await;
        }
        if self.adopt(conn, item, there).await? || there.done {
            return Ok(());
        }
        let imported: Option<String> = sqlx::query_scalar(
            "SELECT task_id FROM imported_tasks WHERE source = $1 AND project_id IN
                (SELECT project_id FROM imports WHERE user_id = $2) LIMIT 1",
        )
        .bind(format!("id:{}", item.id))
        .bind(&self.sync.user_id)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(id) = imported
            && tasks::find(conn, &self.sync.user_id, &id).await.is_ok()
        {
            self.remember(conn, &item.id, &id, there).await?;
            self.look_here(conn, &item.id, &id).await?;
        }
        Ok(())
    }

    /// Whether this is one that we added, without hearing about it then.
    pub(super) async fn adopt(&self, conn: &mut Conn, item: &Item, there: &Base) -> Result<bool> {
        let found: Option<(String, String)> = sqlx::query_as(
            "SELECT task_id, seen FROM sync_new WHERE sync_id = $1 AND project = $2 AND name = $3
             ORDER BY task_id LIMIT 1",
        )
        .bind(&self.sync.id)
        .bind(&there.project)
        .bind(&there.name)
        .fetch_optional(&mut *conn)
        .await?;
        let Some((task_id, seen)) = found else {
            return Ok(false);
        };
        self.remember(conn, &item.id, &task_id, there).await?;
        let seen: Ours = serde_json::from_str(&seen)?;
        set_seen(conn, &self.sync.id, &item.id, &seen).await?;
        // So that others who sync the same project recognize it too.
        let source = format!("id:{}", item.id);
        import::remember(conn, &seen.project, &source, &task_id, false, None).await?;
        sqlx::query("DELETE FROM sync_new WHERE sync_id = $1 AND task_id = $2")
            .bind(&self.sync.id)
            .bind(&task_id)
            .execute(conn)
            .await?;
        Ok(true)
    }

    /// Everything there is known now, so look at everything here.
    pub(super) async fn loaded_all(&self, conn: &mut Conn) -> Result<()> {
        // Adding these again could go on forever.
        let lost: Vec<(String, String)> =
            sqlx::query_as("SELECT task_id, name FROM sync_new WHERE sync_id = $1")
                .bind(&self.sync.id)
                .fetch_all(&mut *conn)
                .await?;
        for (task_id, name) in lost {
            let base = Base {
                gone: true,
                ..Base::default()
            };
            self.remember(conn, &format!("lost:{task_id}"), &task_id, &base)
                .await?;
            let name = shorten(&name, 60).unwrap_or_default();
            let text = format!("“{name}” was sent, but it isn’t there. It’s only here now");
            log(conn, &self.sync.id, &text).await?;
        }
        sqlx::query("DELETE FROM sync_new WHERE sync_id = $1")
            .bind(&self.sync.id)
            .execute(&mut *conn)
            .await?;
        sqlx::query(
            "INSERT INTO sync_queue (sync_id, task_id, at, first)
             SELECT p.sync_id, t.id, $2, 1 FROM tasks t
             JOIN sync_projects p ON p.project_id = t.project_id
             WHERE p.sync_id = $1 AND p.included = 1 AND (t.completed_at IS NULL OR t.id IN
                (SELECT task_id FROM sync_tasks WHERE sync_id = $1))
             ON CONFLICT (sync_id, task_id) DO NOTHING",
        )
        .bind(&self.sync.id)
        .bind(now())
        .execute(conn)
        .await?;
        Ok(())
    }
}

async fn set_seen(conn: &mut Conn, sync_id: &str, remote_id: &str, seen: &Ours) -> Result<()> {
    sqlx::query("UPDATE sync_tasks SET seen = $1 WHERE sync_id = $2 AND remote_id = $3")
        .bind(json!(seen).to_string())
        .bind(sync_id)
        .bind(remote_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Look at a task again later.
async fn requeue(conn: &mut Conn, sync_id: &str, task_id: &str, at: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO sync_queue (sync_id, task_id, at, first) VALUES ($1, $2, $3, 0)
         ON CONFLICT (sync_id, task_id) DO UPDATE SET at = $3",
    )
    .bind(sync_id)
    .bind(task_id)
    .bind(at)
    .execute(conn)
    .await?;
    Ok(())
}

// What to send.

struct Known {
    remote: String,
    base: Base,
    seen: Option<Ours>,
}

struct Plan<'a> {
    sync: &'a Sync,
    /// The IDs there of our projects and sections.
    projects: HashMap<String, String>,
    sections: HashMap<String, String>,
    /// Those of tasks that are new.
    added: HashMap<String, String>,
    looked_at: HashSet<String>,
    sending: Sending,
    toll: Toll,
    names: Vec<String>,
    remarks: Vec<String>,
}

/// A date in the way they write it, along with what we should hear back.
struct Date {
    value: Value,
    recurrence: Option<String>,
    text: Option<String>,
    lang: Option<String>,
}

fn write_date(ours: &Ours, base: &Base) -> Date {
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
    let theirs = base.due_text.clone().filter(|_| same);
    let words = match &ours.recurrence {
        Some(rule) if ours.recurrence == base.recurrence && theirs.is_some() => {
            theirs.map(|text| (rule.clone(), text, base.due_lang.clone()))
        }
        Some(rule) => tasks::parse_date(day).ok().and_then(|due| {
            let mut words = Rule::parse(rule)?.words(due)?;
            if let Some(time) = &ours.due_time {
                words += &format!(" at {time}");
            }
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
        && repeats_there(base)
        && let Some(text) = &base.due_text
    {
        return Date {
            value: json!({ "date": date, "string": text,
                "lang": base.due_lang.as_deref().unwrap_or("en"), "is_recurring": true }),
            recurrence: None,
            text: Some(text.clone()),
            lang: base.due_lang.clone(),
        };
    }
    Date {
        value: json!({ "date": date }),
        ..none
    }
}

fn repeats_there(base: &Base) -> bool {
    base.notes.contains("Repeats: ")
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

impl Plan<'_> {
    fn is_full(&self) -> bool {
        self.sending.commands.len() >= MAX_COMMANDS
    }

    /// Returns the ID of the command.
    fn command(&mut self, kind: &str, temp: Option<&str>, args: Value) -> String {
        let id = new_uuid();
        let mut command = json!({ "type": kind, "uuid": id, "args": args });
        if let Some(temp) = temp {
            command["temp_id"] = temp.into();
        }
        self.sending.commands.push(command);
        id
    }

    fn effect(&mut self, ids: Vec<String>, name: &str, task_id: Option<&str>, what: What) {
        self.sending.effects.push(Effect {
            ids,
            name: shorten(name, 60).unwrap_or_default(),
            task_id: task_id.map(str::to_owned),
            what,
        });
    }

    fn name(&mut self, name: &str) {
        if self.names.len() < 3 {
            let name = shorten(name, 40).unwrap_or_default();
            self.names.push(format!("“{name}”"));
        }
    }

    async fn load(&mut self, conn: &mut Conn) -> Result<()> {
        let sql = format!(
            "SELECT p.remote_id, p.project_id, o.name, o.color, m.layout FROM sync_projects p
             JOIN projects o ON o.id = p.project_id
             JOIN project_members m ON m.project_id = p.project_id AND m.user_id = $2
             WHERE p.sync_id = $1 AND p.included = 1 AND {IS_FIRST}
             ORDER BY p.remote_id"
        );
        let rows: Vec<(String, String, String, String, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(sql))
                .bind(&self.sync.id)
                .bind(&self.sync.user_id)
                .fetch_all(&mut *conn)
                .await?;
        for (remote, id, name, color, layout) in rows {
            if !remote.starts_with("new:") {
                self.projects.insert(id, remote);
                continue;
            }
            if self.is_full() {
                continue;
            }
            let color = match color.as_str() {
                "purple" => "violet",
                "pink" => "magenta",
                "gray" => "charcoal",
                color => color,
            };
            let temp = new_uuid();
            let args = json!({ "name": name, "color": color, "view_style": layout });
            let command = self.command("project_add", Some(&temp), args);
            let what = What::Project {
                id: id.clone(),
                temp: temp.clone(),
            };
            self.effect(vec![command], &name, None, what);
            self.projects.insert(id, temp);
        }
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT section_id, remote_id FROM sync_sections
             WHERE sync_id = $1 AND section_id IS NOT NULL",
        )
        .bind(&self.sync.id)
        .fetch_all(conn)
        .await?;
        self.sections.extend(rows);
        Ok(())
    }

    async fn known(&self, conn: &mut Conn, task_id: &str) -> Result<Option<Known>> {
        let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT remote_id, base, seen FROM sync_tasks WHERE sync_id = $1 AND task_id = $2",
        )
        .bind(&self.sync.id)
        .bind(task_id)
        .fetch_all(conn)
        .await?;
        let known = rows.into_iter().map(|(remote, base, seen)| Known {
            remote,
            base: read_base(&base),
            seen: seen.and_then(|seen| serde_json::from_str(&seen).ok()),
        });
        // One that is still there, if there are more.
        Ok(known.min_by_key(|known| known.base.gone))
    }

    /// Look at a task, after those that it's part of.
    async fn task(&mut self, conn: &mut Conn, task_id: &str, first: bool) -> Result<()> {
        let mut path = vec![task_id.to_owned()];
        while let Some(id) = path.last()
            && let Ok(task) = tasks::find(conn, &self.sync.user_id, id).await
            && let Some(parent) = task.parent_id
        {
            if self.looked_at.contains(&parent) || self.known(conn, &parent).await?.is_some() {
                break;
            }
            path.push(parent);
        }
        while let Some(id) = path.pop() {
            if self.looked_at.insert(id.clone()) {
                self.one(conn, &id, first).await?;
            }
        }
        Ok(())
    }

    async fn one(&mut self, conn: &mut Conn, task_id: &str, first: bool) -> Result<()> {
        let known = self.known(conn, task_id).await?;
        let task = tasks::find(conn, &self.sync.user_id, task_id).await.ok();
        let Some(task) = task else {
            return match known {
                Some(known) => self.delete(conn, task_id, known).await,
                None => Ok(()),
            };
        };
        // In a project that isn't synced, it doesn't concern them.
        if !self.projects.contains_key(&task.project_id) {
            return Ok(());
        }
        let ours = Ours::from(&task);
        let Some(known) = known else {
            return self.add(conn, &task, ours, first).await;
        };
        if known.base.gone {
            return Ok(());
        }
        let Some(seen) = known.seen else {
            // What was different before stays like that.
            set_seen(conn, &self.sync.id, &known.remote, &ours).await?;
            return self.skip_notes(conn, task_id).await;
        };
        self.change(conn, &task, &known.remote, known.base, seen, ours)
            .await?;
        self.notes(conn, &task, &known.remote).await
    }

    /// The parent or section there.
    async fn place(
        &mut self,
        conn: &mut Conn,
        ours: &Ours,
    ) -> Result<(Option<String>, Option<String>)> {
        if let Some(parent) = &ours.parent {
            if let Some(temp) = self.added.get(parent) {
                return Ok((Some(temp.clone()), None));
            }
            let known = self.known(conn, parent).await?;
            if let Some(known) = known.filter(|known| !known.base.gone) {
                return Ok((Some(known.remote), None));
            }
        }
        let Some(id) = &ours.section else {
            return Ok((None, None));
        };
        if let Some(remote) = self.sections.get(id) {
            return Ok((None, Some(remote.clone())));
        }
        let name: Option<String> =
            sqlx::query_scalar("SELECT name FROM sections WHERE id = $1 AND project_id = $2")
                .bind(id)
                .bind(&ours.project)
                .fetch_optional(conn)
                .await?;
        let (Some(name), Some(project)) = (name, self.projects.get(&ours.project).cloned()) else {
            return Ok((None, None));
        };
        let temp = new_uuid();
        let args = json!({ "name": name, "project_id": project });
        let command = self.command("section_add", Some(&temp), args);
        let what = What::Section {
            id: id.clone(),
            temp: temp.clone(),
        };
        self.effect(vec![command], &name, None, what);
        self.sections.insert(id.clone(), temp.clone());
        Ok((None, Some(temp)))
    }

    async fn add(&mut self, conn: &mut Conn, task: &Task, ours: Ours, first: bool) -> Result<()> {
        if ours.done {
            return Ok(());
        }
        // Sent already, and we'll hear about it. Or it came from there and is gone or
        // completed by now, so it isn't new.
        let is_known: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM sync_new WHERE sync_id = $1 AND task_id = $2) +
                (SELECT COUNT(*) FROM imported_tasks i
                 JOIN imports m ON m.project_id = i.project_id
                 JOIN sync_projects p ON p.sync_id = $1 AND m.key = 'csv:' || p.remote_id
                 WHERE i.task_id = $2 AND i.source LIKE 'id:%')",
        )
        .bind(&self.sync.id)
        .bind(&task.id)
        .fetch_one(&mut *conn)
        .await?;
        if is_known > 0 {
            return Ok(());
        }
        if first {
            // It's probably the same, from before there was a sync.
            let same: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sync_tasks s JOIN tasks t ON t.id = s.task_id
                 WHERE s.sync_id = $1 AND t.project_id = $2 AND t.content = $3",
            )
            .bind(&self.sync.id)
            .bind(&task.project_id)
            .bind(&task.content)
            .fetch_one(&mut *conn)
            .await?;
            if same > 0 {
                let name = shorten(&task.content, 60).unwrap_or_default();
                let what = "wasn’t added there, as one with the same name is there already";
                self.remarks.push(format!("“{name}” {what}"));
                return Ok(());
            }
        }
        let (parent, section) = self.place(conn, &ours).await?;
        let project = self.projects[&ours.project].clone();
        let date = write_date(&ours, &Base::default());
        let labels: Vec<_> = ours.labels.iter().cloned().collect();
        let description = own_description(&ours.description, "");
        let mut args = json!({
            "content": ours.name, "description": description, "project_id": project,
            "priority": 5 - ours.priority, "labels": labels,
        });
        if ours.due_date.is_some() {
            args["due"] = date.value.clone();
        }
        if let Some(parent) = &parent {
            args["parent_id"] = json!(parent);
        } else if let Some(section) = &section {
            args["section_id"] = json!(section);
        }
        let temp = new_uuid();
        let command = self.command("item_add", Some(&temp), args);
        let base = Base {
            name: shorten(&ours.name, tasks::MAX_CONTENT).unwrap_or_default(),
            description,
            priority: ours.priority,
            due_date: ours.due_date.clone(),
            due_time: ours.due_time.clone(),
            recurrence: date.recurrence,
            labels: ours.labels.clone(),
            project,
            section,
            parent,
            raw_labels: labels,
            due_text: date.text,
            due_lang: date.lang,
            echo: ours.recurrence.is_some(),
            ..Base::default()
        };
        self.toll.added += 1;
        self.name(&ours.name);
        self.added.insert(task.id.clone(), temp.clone());
        let what = What::Add {
            temp: temp.clone(),
            base,
            seen: ours,
        };
        self.effect(vec![command], &task.content, Some(&task.id), what);
        self.notes(conn, task, &temp).await
    }

    /// Only what changed here, unless it's the same there already.
    async fn change(
        &mut self,
        conn: &mut Conn,
        task: &Task,
        remote: &str,
        before: Base,
        seen: Ours,
        ours: Ours,
    ) -> Result<()> {
        if ours == seen {
            return Ok(());
        }
        let mut base = before.clone();
        let mut commands = vec![];
        if seen.done && !ours.done && before.done {
            commands.push(self.command("item_uncomplete", None, json!({ "id": remote })));
            base.done = false;
        }

        let mut args = json!({ "id": remote });
        let mut lost = false;
        if ours.name != seen.name && ours.name != before.name {
            args["content"] = json!(ours.name);
            base.name = shorten(&ours.name, tasks::MAX_CONTENT).unwrap_or_default();
            lost = true;
        }
        if ours.description != seen.description && ours.description != before.description {
            let own = own_description(&ours.description, &before.notes);
            lost |= own.is_empty();
            args["description"] = json!(own);
            base.description = with_notes(&own, &before.notes);
        }
        if ours.priority != seen.priority && ours.priority != before.priority {
            args["priority"] = json!(5 - ours.priority);
            base.priority = ours.priority;
        }
        if ours.labels != seen.labels {
            let stays = |label: &&String| match clean_label(label) {
                Ok(label) => ours.labels.contains(&label) || !seen.labels.contains(&label),
                Err(_) => true,
            };
            let mut labels: Vec<String> = before.raw_labels.iter().filter(stays).cloned().collect();
            let new = ours.labels.difference(&seen.labels);
            labels.extend(new.filter(|l| !before.labels.contains(*l)).cloned());
            if labels != before.raw_labels {
                lost |= labels.is_empty();
                args["labels"] = json!(labels);
                base.labels = labels.iter().filter_map(|l| clean_label(l).ok()).collect();
                base.raw_labels = labels;
            }
        }
        let theirs = (&before.due_date, &before.due_time, &before.recurrence);
        let mut once_done = None;
        if ours.schedule() != seen.schedule() && ours.schedule() != theirs {
            let date = write_date(&ours, &before);
            if ours.recurrence.is_some()
                && date.recurrence.is_none()
                && seen.recurrence != ours.recurrence
            {
                let name = shorten(&ours.name, 60).unwrap_or_default();
                let what = "repeats in a way that can’t be sent, so only its date was";
                self.remarks.push(format!("“{name}” {what}"));
            }
            base.due_date = ours.due_date.clone();
            base.due_time = ours.due_time.clone();
            base.recurrence = date.recurrence.clone();
            base.due_text = date.text;
            base.due_lang = date.lang;
            base.echo = base.recurrence.is_some();
            // Completed once, which should count there too.
            let was_done = ours.done_at > seen.done_at && !ours.done && !seen.done;
            if was_done && base.recurrence.is_some() && before.recurrence.is_some() {
                once_done = Some(date.value);
            } else {
                args["due"] = date.value;
            }
        }
        if args.as_object().is_some_and(|args| args.len() > 1) {
            commands.push(self.command("item_update", None, args));
        }
        if let Some(due) = once_done {
            let args = json!({ "id": remote, "due": due, "is_forward": 1, "reset_subtasks": 0 });
            commands.push(self.command("item_update_date_complete", None, args));
        }

        if ours.has_moved(&seen) {
            let (parent, section) = self.place(conn, &ours).await?;
            let project = self.projects[&ours.project].clone();
            let same = parent == before.parent
                && project == before.project
                && (parent.is_some() || section == before.section);
            if !same {
                let mut args = json!({ "id": remote });
                match (&parent, &section) {
                    (Some(parent), _) => args["parent_id"] = json!(parent),
                    (None, Some(section)) => args["section_id"] = json!(section),
                    (None, None) => args["project_id"] = json!(project),
                }
                commands.push(self.command("item_move", None, args));
                (base.parent, base.section, base.project) = (parent, section, project);
            }
        }

        if ours.done && !seen.done && !before.done {
            // The next one opens when it repeats there and we don't know how.
            let command = match repeats_there(&before) {
                true => self.command("item_close", None, json!({ "id": remote })),
                false => {
                    let at = task.completed_at.unwrap_or_else(now);
                    let at = chrono::DateTime::from_timestamp_millis(at).unwrap_or_default();
                    let at = at.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
                    let args = json!({ "id": remote, "date_completed": at });
                    self.command("item_complete", None, args)
                }
            };
            commands.push(command);
            base.done = true;
            self.toll.completed += 1;
            self.name(&before.name);
        }
        if lost {
            self.toll.overwritten += 1;
            self.name(&before.name);
        }
        if commands.is_empty() {
            return set_seen(conn, &self.sync.id, remote, &ours).await;
        }
        let what = What::Change {
            remote: remote.to_owned(),
            base,
            seen: ours,
        };
        self.effect(commands, &task.content, Some(&task.id), what);
        Ok(())
    }

    /// Someone deleted it here, or it's gone for another reason.
    async fn delete(&mut self, conn: &mut Conn, task_id: &str, known: Known) -> Result<()> {
        if !self.sync.deletes_there.0 || known.base.gone || known.base.done {
            return Ok(());
        }
        // Only what someone deleted by itself, which this proves.
        let user_id = &self.sync.user_id;
        let Some((project_id, deleted)) = tasks::find_deleted(conn, user_id, task_id).await? else {
            return Ok(());
        };
        if self.projects.get(&project_id) != Some(&known.base.project) {
            return Ok(());
        }
        let at: i64 = sqlx::query_scalar("SELECT deleted_at FROM deleted_tasks WHERE id = $1")
            .bind(task_id)
            .fetch_one(&mut *conn)
            .await?;
        if at + UNDO_MS > now() {
            return requeue(conn, &self.sync.id, task_id, at + UNDO_MS).await;
        }
        let ids: Vec<String> = deleted.tasks.iter().map(|task| task.id.clone()).collect();
        for id in &ids {
            let Some(part) = self.known(conn, id).await? else {
                continue;
            };
            // What is part of it there goes along, also if it's still here.
            let children: Vec<String> = sqlx::query_scalar(
                "SELECT task_id FROM sync_tasks WHERE sync_id = $1 AND base LIKE $2",
            )
            .bind(&self.sync.id)
            .bind(format!("%\"parent\":{}%", json!(part.remote)))
            .fetch_all(&mut *conn)
            .await?;
            for child in children {
                if tasks::find(conn, user_id, &child).await.is_ok() {
                    let name = shorten(&known.base.name, 60).unwrap_or_default();
                    let what = "wasn’t deleted there, as a part of it is still here";
                    self.remarks.push(format!("“{name}” {what}"));
                    return Ok(());
                }
            }
        }
        let command = self.command("item_delete", None, json!({ "id": known.remote }));
        self.toll.deleted += deleted
            .tasks
            .iter()
            .filter(|task| task.completed_at.is_none())
            .count()
            .max(1);
        self.name(&known.base.name);
        let what = What::Delete {
            remote: known.remote,
            ids,
        };
        self.effect(vec![command], &known.base.name, Some(task_id), what);
        Ok(())
    }

    /// Comments that are new here.
    async fn notes(&mut self, conn: &mut Conn, task: &Task, remote: &str) -> Result<()> {
        if task.comment_count == 0 {
            return Ok(());
        }
        let notes: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, content FROM comments WHERE task_id = $1 AND id NOT IN
                (SELECT comment_id FROM sync_comments WHERE sync_id = $2)
             ORDER BY created_at, id LIMIT $3",
        )
        .bind(&task.id)
        .bind(&self.sync.id)
        .bind(MAX_NOTES)
        .fetch_all(&mut *conn)
        .await?;
        if notes.len() as i64 == MAX_NOTES {
            requeue(conn, &self.sync.id, &task.id, now() + SOON_MS).await?;
        }
        for (id, content) in notes {
            let text: String = content.chars().take(15_000).collect();
            let temp = new_uuid();
            let args = json!({ "item_id": remote, "content": text });
            let command = self.command("note_add", Some(&temp), args);
            let what = What::Note { id, temp, text };
            self.effect(vec![command], &task.content, Some(&task.id), what);
        }
        Ok(())
    }

    /// Those from before aren't sent.
    async fn skip_notes(&self, conn: &mut Conn, task_id: &str) -> Result<()> {
        sqlx::query(
            "INSERT INTO sync_comments (sync_id, remote_id, comment_id, base)
             SELECT $1, 'old:' || c.id, c.id, '' FROM comments c WHERE c.task_id = $2
                AND c.id NOT IN (SELECT comment_id FROM sync_comments WHERE sync_id = $1)
             ON CONFLICT (sync_id, remote_id) DO NOTHING",
        )
        .bind(&self.sync.id)
        .bind(task_id)
        .execute(conn)
        .await?;
        Ok(())
    }
}

fn new_uuid() -> String {
    uuid::Uuid::new_v4().to_string()
}

// Sending it.

impl App {
    /// Send what changed here, after taking over what changed there.
    pub(super) async fn send_changes(&self, sync: &Sync, token: &str) -> Result<()> {
        let mut has_sent = false;
        let mut is_mine = false;
        for round in 0..ROUNDS {
            if round > 0 {
                tokio::time::sleep(BETWEEN).await;
            }
            if !self.may_sync() || self.shutdown.is_cancelled() {
                break;
            }
            let mut tx = self.write().await?;
            // Not when the user changed something, or before we know what is there.
            let latest: Option<Sync> = sqlx::query_as(
                "UPDATE account_syncs SET busy_until = $1 WHERE id = $2 AND version = $3
                    AND state = 'on' AND direction <> 'here' AND reload = 0 AND sending IS NULL
                    AND cursor IS NOT NULL AND (busy_until < $4 OR $5 = 1)
                 RETURNING *",
            )
            .bind(now() + BUSY_MS)
            .bind(&sync.id)
            .bind(sync.version)
            .bind(now())
            .bind(i64::from(is_mine))
            .fetch_optional(&mut *tx)
            .await?;
            let Some(mut latest) = latest else {
                break;
            };
            is_mine = true;
            for id in new_projects(&mut tx, &latest).await? {
                add_project(&mut tx, &latest.id, &id).await?;
            }
            let rows: Vec<(String, i64)> = sqlx::query_as(
                "SELECT task_id, first FROM sync_queue WHERE sync_id = $1 AND at <= $2
                 ORDER BY at, task_id LIMIT $3",
            )
            .bind(&sync.id)
            .bind(now())
            .bind(AT_ONCE)
            .fetch_all(&mut *tx)
            .await?;
            if rows.is_empty() && !has_projects(&mut tx, &latest).await? {
                tx.commit().await?;
                break;
            }
            let mut plan = Plan {
                sync: &latest,
                projects: HashMap::new(),
                sections: HashMap::new(),
                added: HashMap::new(),
                looked_at: HashSet::new(),
                sending: Sending::default(),
                toll: Toll::default(),
                names: vec![],
                remarks: vec![],
            };
            plan.load(&mut tx).await?;
            for (task_id, first) in rows {
                if plan.is_full() {
                    break;
                }
                // First, as this can put it back for later.
                sqlx::query("DELETE FROM sync_queue WHERE sync_id = $1 AND task_id = $2")
                    .bind(&sync.id)
                    .bind(&task_id)
                    .execute(&mut *tx)
                    .await?;
                plan.task(&mut tx, &task_id, first != 0).await?;
            }
            let Plan {
                sending,
                toll,
                names,
                remarks,
                ..
            } = plan;
            let mut sent = Sent::read(&latest);
            if sent.since < now() - DAY_MS {
                sent = Sent {
                    since: now(),
                    ..Sent::default()
                };
            }
            let all: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM sync_tasks s JOIN tasks t ON t.id = s.task_id
                 WHERE s.sync_id = $1 AND t.completed_at IS NULL",
            )
            .bind(&sync.id)
            .fetch_one(&mut *tx)
            .await?;
            let all = all as usize + sent.toll.deleted + sent.toll.completed + toll.completed;
            if toll != Toll::default() && sent.is_too_much(&toll, all + toll.deleted) {
                let asked = waiting(&mut tx, &sync.id, &toll).await?;
                // Nothing of this happened, so it's still in the queue.
                drop(tx);
                let problem = asked.describe(&names, "here", "there");
                sent.asked = Some(asked);
                sqlx::query("UPDATE account_syncs SET sent = $1 WHERE id = $2")
                    .bind(json!(sent).to_string())
                    .bind(&sync.id)
                    .execute(&self.db)
                    .await?;
                return self.stop_sync(sync, "held", &problem).await;
            }
            if !remarks.is_empty() {
                let text: Vec<_> = remarks.into_iter().take(20).collect();
                log(&mut tx, &sync.id, &text.join("\n")).await?;
            }
            if sending.commands.is_empty() {
                tx.commit().await?;
                continue;
            }
            sent.toll = sent.toll.plus(&toll);
            let stored = json!(sending).to_string();
            sqlx::query("UPDATE account_syncs SET sending = $1, sent = $2 WHERE id = $3")
                .bind(&stored)
                .bind(json!(sent).to_string())
                .bind(&sync.id)
                .execute(&mut *tx)
                .await?;
            tx.commit().await?;
            latest.sending = Some(stored);
            has_sent = true;
            if let Err(failure) = self.send(&latest, token).await? {
                return self.sync_failed(sync, failure).await;
            }
        }
        if !is_mine {
            return Ok(());
        }
        // Hear what became of it soon.
        let is_open = self.syncs.open.lock().unwrap().contains_key(&sync.user_id);
        let wait = match (has_sent, is_open) {
            (true, _) => 1000,
            (false, true) => OFTEN_MS,
            (false, false) => SELDOM_MS,
        };
        sqlx::query(
            "UPDATE account_syncs SET busy_until = 0, next_at = COALESCE(
                (SELECT MIN(q.at) FROM sync_queue q WHERE q.sync_id = $2 AND q.at < $1), $1)
             WHERE id = $2",
        )
        .bind(now() + spread(wait))
        .bind(&sync.id)
        .execute(&self.db)
        .await?;
        if has_sent {
            self.hub.notify([sync.user_id.clone()]);
        }
        Ok(())
    }

    /// Send what is stored, and remember how that went.
    pub(super) async fn send(&self, sync: &Sync, token: &str) -> Result<Result<(), Failure>> {
        let text = sync.sending.as_deref().unwrap_or_default();
        let sending: Sending = serde_json::from_str(text).unwrap_or_default();
        let reply = match post(self, token, &sending.commands).await {
            Ok(reply) => reply,
            Err(failure) => return Ok(Err(failure)),
        };
        let mut tx = self.write().await?;
        let mut done = Done {
            sync,
            map: reply.temp_id_mapping,
            counts: Counts::default(),
        };
        for effect in sending.effects {
            let results = effect.ids.iter().map(|id| reply.sync_status.get(id));
            let problem = results
                .map(|result| match result {
                    Some(Value::String(text)) if text == "ok" => None,
                    Some(problem) => Some(Problem::read(problem)),
                    None => Some(Problem::default()),
                })
                .find_map(|problem| problem);
            match problem {
                None => done.remember(&mut tx, effect).await?,
                Some(problem) => done.failed(&mut tx, effect, problem).await?,
            }
        }
        if let Some(text) = done.counts.describe() {
            let text = text.replacen("Tasks:", "Sent there:", 1);
            log(&mut tx, &sync.id, &text).await?;
        }
        sqlx::query("UPDATE account_syncs SET sending = NULL WHERE id = $1")
            .bind(&sync.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Ok(()))
    }
}

/// How much more there is to send than what was looked at.
async fn waiting(conn: &mut Conn, sync_id: &str, toll: &Toll) -> Result<Toll> {
    let (new, deleted): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT COUNT(*) FROM sync_queue q JOIN tasks t ON t.id = q.task_id
                WHERE q.sync_id = $1 AND t.completed_at IS NULL AND q.task_id NOT IN
                    (SELECT task_id FROM sync_tasks WHERE sync_id = $1)),
            (SELECT COUNT(*) FROM sync_queue q JOIN deleted_tasks d ON d.id = q.task_id
                JOIN sync_tasks s ON s.task_id = q.task_id AND s.sync_id = $1
                WHERE q.sync_id = $1)",
    )
    .bind(sync_id)
    .fetch_one(conn)
    .await?;
    let more = |count: usize, waiting: i64| match count {
        0 => 0,
        count => count + waiting as usize,
    };
    Ok(Toll {
        added: more(toll.added, new),
        deleted: more(toll.deleted, deleted),
        ..toll.clone()
    })
}

async fn post(app: &App, token: &str, commands: &[Value]) -> Result<Reply, Failure> {
    let fail = |text: &str| Failure::Temporary(text.to_owned());
    if commands.is_empty() {
        return Ok(Reply::default());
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
            return Ok(Reply {
                sync_status: ids.map(|id| (id.to_owned(), told.clone())).collect(),
                ..Reply::default()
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

#[derive(Default)]
struct Problem {
    text: String,
    is_gone: bool,
    /// It could work later.
    is_temporary: bool,
}

impl Problem {
    fn read(value: &Value) -> Self {
        let status = value["http_code"].as_i64().unwrap_or(400);
        let tag = value["error_tag"].as_str().unwrap_or_default();
        Self {
            text: shorten(value["error"].as_str().unwrap_or_default(), 200).unwrap_or_default(),
            is_gone: status == 404 || tag.ends_with("NOT_FOUND"),
            is_temporary: status == 429 || status >= 500,
        }
    }
}

struct Done<'a> {
    sync: &'a Sync,
    /// The IDs of what was new.
    map: HashMap<String, String>,
    counts: Counts,
}

impl Done<'_> {
    fn real(&self, id: &str) -> String {
        self.map.get(id).cloned().unwrap_or(id.to_owned())
    }

    fn base(&self, base: Base) -> Base {
        Base {
            project: self.real(&base.project),
            section: base.section.map(|id| self.real(&id)),
            parent: base.parent.map(|id| self.real(&id)),
            ..base
        }
    }

    async fn link(&self, conn: &mut Conn, remote: &str, task: &str, base: &Base) -> Result<()> {
        sqlx::query(
            "INSERT INTO sync_tasks (sync_id, remote_id, task_id, base) VALUES ($1, $2, $3, $4)
             ON CONFLICT (sync_id, remote_id) DO UPDATE SET task_id = $3, base = $4",
        )
        .bind(&self.sync.id)
        .bind(remote)
        .bind(task)
        .bind(json!(base).to_string())
        .execute(conn)
        .await?;
        Ok(())
    }

    async fn remember(&mut self, conn: &mut Conn, effect: Effect) -> Result<()> {
        let sync_id = &self.sync.id;
        let task_id = effect.task_id.unwrap_or_default();
        match effect.what {
            What::Project { id, temp } => {
                let Some(remote) = self.map.get(&temp) else {
                    let problem = Problem::default();
                    return self.no_project(conn, &id, &effect.name, problem).await;
                };
                sqlx::query(
                    "UPDATE sync_projects SET remote_id = $1 WHERE sync_id = $2 AND remote_id = $3",
                )
                .bind(remote)
                .bind(sync_id)
                .bind(format!("new:{id}"))
                .execute(&mut *conn)
                .await?;
                // Importing the same later goes there too.
                let key = format!("csv:{remote}");
                remember_import(conn, &self.sync.user_id, &key, &id).await?;
            }
            What::Section { id, temp } => {
                // Otherwise it's found by its name later.
                if let Some(remote) = self.map.get(&temp) {
                    sqlx::query(
                        "INSERT INTO sync_sections (sync_id, remote_id, section_id, name)
                         SELECT $1, $2, s.id, s.name FROM sections s WHERE s.id = $3
                         ON CONFLICT (sync_id, remote_id) DO NOTHING",
                    )
                    .bind(sync_id)
                    .bind(remote)
                    .bind(&id)
                    .execute(conn)
                    .await?;
                }
            }
            What::Add { temp, base, seen } => {
                let base = self.base(base);
                self.counts.added += 1;
                let Some(remote) = self.map.get(&temp) else {
                    // It can be recognized when everything is loaded again.
                    sqlx::query(
                        "INSERT INTO sync_new (sync_id, task_id, project, name, seen)
                         VALUES ($1, $2, $3, $4, $5)
                         ON CONFLICT (sync_id, task_id) DO NOTHING",
                    )
                    .bind(sync_id)
                    .bind(&task_id)
                    .bind(&base.project)
                    .bind(&base.name)
                    .bind(json!(seen).to_string())
                    .execute(&mut *conn)
                    .await?;
                    sqlx::query("UPDATE account_syncs SET reload = 1 WHERE id = $1")
                        .bind(sync_id)
                        .execute(conn)
                        .await?;
                    return Ok(());
                };
                self.link(conn, remote, &task_id, &base).await?;
                set_seen(conn, sync_id, remote, &seen).await?;
                // So that an import doesn't add it again.
                let source = format!("id:{remote}");
                import::remember(conn, &seen.project, &source, &task_id, false, None).await?;
            }
            What::Change { remote, base, seen } => {
                let base = self.base(base);
                self.link(conn, &remote, &task_id, &base).await?;
                set_seen(conn, sync_id, &remote, &seen).await?;
                match seen.done {
                    true => self.counts.completed += 1,
                    false => self.counts.updated += 1,
                }
            }
            What::Note { id, temp, text } => {
                let remote = self.map.get(&temp).cloned();
                self.note(conn, &id, remote, &text).await?;
            }
            What::Delete { remote, ids } => {
                self.counts.deleted += 1;
                for id in &ids {
                    sqlx::query("DELETE FROM sync_tasks WHERE sync_id = $1 AND task_id = $2")
                        .bind(sync_id)
                        .bind(id)
                        .execute(&mut *conn)
                        .await?;
                    // It's new there when someone restores it here.
                    sqlx::query(
                        "DELETE FROM imported_tasks WHERE task_id = $1 AND project_id IN
                            (SELECT project_id FROM imports WHERE user_id = $2)",
                    )
                    .bind(id)
                    .bind(&self.sync.user_id)
                    .execute(&mut *conn)
                    .await?;
                }
                sqlx::query("DELETE FROM sync_tasks WHERE sync_id = $1 AND remote_id = $2")
                    .bind(sync_id)
                    .bind(&remote)
                    .execute(conn)
                    .await?;
            }
        }
        Ok(())
    }

    async fn note(
        &self,
        conn: &mut Conn,
        id: &str,
        remote: Option<String>,
        text: &str,
    ) -> Result<()> {
        sqlx::query(
            "INSERT INTO sync_comments (sync_id, remote_id, comment_id, base)
             VALUES ($1, $2, $3, $4) ON CONFLICT (sync_id, remote_id) DO NOTHING",
        )
        .bind(&self.sync.id)
        .bind(remote.unwrap_or_else(|| format!("old:{id}")))
        .bind(id)
        .bind(text)
        .execute(conn)
        .await?;
        Ok(())
    }

    /// Don't add it, as trying again could add many.
    async fn no_project(
        &mut self,
        conn: &mut Conn,
        id: &str,
        name: &str,
        problem: Problem,
    ) -> Result<()> {
        sqlx::query("UPDATE sync_projects SET included = 0 WHERE sync_id = $1 AND remote_id = $2")
            .bind(&self.sync.id)
            .bind(format!("new:{id}"))
            .execute(conn)
            .await?;
        self.remark(
            name,
            "couldn’t be added there, so it isn’t synced",
            &problem,
        );
        Ok(())
    }

    fn remark(&mut self, name: &str, what: &str, problem: &Problem) {
        let end = match problem.text.as_str() {
            "" => String::new(),
            text => format!(": {text}"),
        };
        self.counts.remarks.push(format!("“{name}” {what}{end}"));
    }

    async fn failed(&mut self, conn: &mut Conn, effect: Effect, problem: Problem) -> Result<()> {
        if let (true, Some(task_id)) = (problem.is_temporary, &effect.task_id) {
            return requeue(conn, &self.sync.id, task_id, now() + UNDO_MS).await;
        }
        let name = effect.name;
        match effect.what {
            What::Project { id, .. } => self.no_project(conn, &id, &name, problem).await?,
            // Its tasks tell about it.
            What::Section { .. } => {}
            // It's tried again when it changes.
            What::Add { .. } => self.remark(&name, "couldn’t be added there", &problem),
            What::Change { remote, seen, .. } => {
                if problem.is_gone {
                    let task_id = effect.task_id.unwrap_or_default();
                    let gone = Base {
                        gone: true,
                        ..Base::default()
                    };
                    self.link(conn, &remote, &task_id, &gone).await?;
                }
                set_seen(conn, &self.sync.id, &remote, &seen).await?;
                self.remark(&name, "couldn’t be changed there", &problem);
            }
            What::Note { id, text, .. } => self.note(conn, &id, None, &text).await?,
            What::Delete { remote, ids } if problem.is_gone => {
                let what = What::Delete { remote, ids };
                let effect = Effect {
                    ids: vec![],
                    name,
                    task_id: effect.task_id,
                    what,
                };
                Box::pin(self.remember(conn, effect)).await?;
            }
            What::Delete { .. } => self.remark(&name, "couldn’t be deleted there", &problem),
        }
        Ok(())
    }
}
