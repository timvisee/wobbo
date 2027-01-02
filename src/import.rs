//! Adds many projects and tasks at once. Clients read the files of other apps
//! and send what they found, see `web/src/lib/import.ts`.

use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use axum::{Json, extract::State};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    App,
    audit::{self, Area},
    auth::{User, clean_text, hex},
    bulk::Bulk,
    db::{Conn, client_id, happened_ever, id_taken, new_id, now},
    error::{Error, Result},
    look, projects,
    reimport::{self, Elsewhere, Here, There},
    tasks::{self, Deleted, MAX_LEVELS, Task, TaskInput},
    waiting,
};

/// Size of the largest import, in bytes and tasks.
pub const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_TASKS: usize = 20_000;
/// Projects and sections, which are few unless someone wants to cause trouble.
const MAX_PLACES: usize = 10_000;
const MAX_PROJECTS: usize = 1000;
const MAX_COMMENTS: usize = 50_000;
/// Times that something was completed. Enough for years of daily tasks.
const MAX_DONE: usize = 100_000;
/// Names of tasks along with those that they are part of, for all of them together.
const MAX_PATH_BYTES: usize = 64 * 1024 * 1024;
/// How often to tell how far it is.
const TELL_EVERY: Duration = Duration::from_millis(150);

#[derive(Deserialize)]
pub struct Import {
    projects: Vec<ImportProject>,
    #[serde(default)]
    preview: bool,
    /// Also take over what changed in the other app since the last import.
    #[serde(default)]
    update: bool,
    /// Added to all tasks that are new here.
    label: Option<String>,
    /// More than one. Older versions of the page only know the one above.
    #[serde(default)]
    labels: Vec<String>,
    /// Tell how far this is through the live connection, with this ID.
    progress: Option<String>,
}

#[derive(Deserialize)]
struct ImportProject {
    /// Chosen by the client, to recognize an import that is sent again.
    id: String,
    /// Tells what it is, to recognize when someone imports the same again.
    key: Option<String>,
    /// Put the tasks in the inbox rather than in a new project.
    inbox: bool,
    name: String,
    color: String,
    layout: String,
    look: Option<look::Look>,
    /// The picture that is part of the look, as base64.
    image: Option<String>,
    archived: bool,
    #[serde(default)]
    favorite: bool,
    view: Option<serde_json::Map<String, Value>>,
    sections: Vec<String>,
    /// Positions of those that are archived, for a new project.
    #[serde(default)]
    archived_sections: Vec<usize>,
    /// Subtasks come after their parent.
    tasks: Vec<ImportTask>,
}

#[derive(Deserialize)]
struct ImportTask {
    /// Its ID in the file, if it has one.
    source: Option<String>,
    /// Has no references to other things, these are positions in the lists.
    task: TaskInput,
    section: Option<usize>,
    parent: Option<usize>,
    /// The task that it waits for, which may be further on.
    waits_for: Option<usize>,
    /// The ID in the file of one in another project that it waits for.
    waits_outside: Option<String>,
    completed_at: Option<i64>,
    /// Every time that the user completed it. When left out, that is once for a
    /// completed task.
    done: Option<Vec<ImportDone>>,
    /// The user has to do it. Others may not exist here.
    #[serde(default)]
    mine: bool,
    /// Who added it through a guest link.
    guest_name: Option<String>,
    comments: Vec<ImportComment>,
}

impl ImportTask {
    /// Whether something in it goes to a task.
    fn has_link(&self) -> bool {
        let texts = [&self.task.content, &self.task.description];
        let mut texts = texts.into_iter().flatten();
        let mut comments = self.comments.iter().map(|comment| &comment.content);
        texts.any(|text| text.contains("?task=")) || comments.any(|text| text.contains("?task="))
    }

    fn name(&self) -> Option<&str> {
        self.task.content.as_deref().map(str::trim)
    }
}

#[derive(Deserialize)]
struct ImportDone {
    at: i64,
    due_date: Option<String>,
}

#[derive(Deserialize)]
struct ImportComment {
    content: String,
    at: Option<i64>,
}

/// Where a project goes that is here already.
struct Before {
    project_id: String,
    /// When it was imported, if that is known.
    at: Option<i64>,
    /// It is an export of this very project.
    own: bool,
}

/// Find what the user imported before, or what looks the same. Not in `used`,
/// as two projects in a file are never the same.
async fn find_before(
    conn: &mut Conn,
    user_id: &str,
    project: &ImportProject,
    used: &HashSet<String>,
) -> Result<Option<Before>> {
    let Some(key) = &project.key else {
        return Ok(None);
    };
    let mine: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT p.id, p.name, p.is_inbox FROM projects p
         JOIN project_members m ON m.project_id = p.id AND m.user_id = $1
         ORDER BY m.position, p.id",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let free = |id: &str| !used.contains(id) && mine.iter().any(|(mine, ..)| mine == id);
    if let Some(id) = key.strip_prefix("wobbo:").filter(|id| free(id)) {
        return Ok(Some(Before {
            project_id: id.to_owned(),
            at: None,
            own: true,
        }));
    }
    let known: Vec<(String, i64)> = sqlx::query_as(
        // Someone else in it can have imported the same, such as when it's shared there too.
        "SELECT i.project_id, i.at FROM imports i
         JOIN project_members m ON m.project_id = i.project_id AND m.user_id = $1
         WHERE i.key = $2 ORDER BY CASE WHEN i.user_id = $1 THEN 0 ELSE 1 END, i.at DESC",
    )
    .bind(user_id)
    .bind(key)
    .fetch_all(&mut *conn)
    .await?;
    if let Some((project_id, at)) = known.into_iter().find(|(id, _)| free(id)) {
        return Ok(Some(Before {
            project_id,
            at: Some(at),
            own: false,
        }));
    }
    // Files without an ID get another key when anything in them changes. Other
    // projects can have the same name, but not the same tasks.
    let names: HashSet<_> = project.tasks.iter().filter_map(ImportTask::name).collect();
    for (id, name, is_inbox) in &mine {
        let same = match project.inbox {
            true => *is_inbox != 0,
            false => *is_inbox == 0 && name.to_lowercase() == project.name.trim().to_lowercase(),
        };
        if !same || used.contains(id) {
            continue;
        }
        let here: HashSet<String> =
            sqlx::query_scalar("SELECT DISTINCT content FROM tasks WHERE project_id = $1")
                .bind(id)
                .fetch_all(&mut *conn)
                .await?
                .into_iter()
                .collect();
        let both = names.iter().filter(|name| here.contains(**name)).count();
        if both > 0 && both * 3 >= names.len().min(here.len()) {
            return Ok(Some(Before {
                project_id: id.clone(),
                at: None,
                own: false,
            }));
        }
    }
    Ok(None)
}

/// Finds which tasks of an import are in a project already.
#[derive(Default)]
struct Matcher {
    /// By what it was in the file.
    known: HashMap<String, Known>,
    /// Tasks in the project, with when they were completed.
    here: HashMap<String, Option<i64>>,
    /// By name, with what they are part of.
    names: HashMap<String, Vec<(String, Option<String>)>>,
    /// Names of what is in the trash.
    trash: HashMap<String, usize>,
    trash_ids: HashSet<String>,
    /// Tasks that something in the file was matched with, now or before.
    taken: HashSet<String>,
}

struct Known {
    /// The task it became.
    id: String,
    /// Whether it was done.
    done: bool,
    /// See `There::seen`.
    seen: Option<String>,
}

enum Match {
    Here(String),
    /// It was deleted, or moved to another project.
    Gone,
    New,
}

impl Matcher {
    async fn load(conn: &mut Conn, project_id: &str) -> Result<Self> {
        let mut found = Self::default();
        let known: Vec<(String, String, i64, Option<String>)> = sqlx::query_as(
            "SELECT source, task_id, done, seen FROM imported_tasks WHERE project_id = $1",
        )
        .bind(project_id)
        .fetch_all(&mut *conn)
        .await?;
        for (source, id, done, seen) in known {
            let done = done != 0;
            found.known.insert(source, Known { id, done, seen });
        }
        let here: Vec<(String, Option<String>, String, Option<i64>)> = sqlx::query_as(
            "SELECT id, parent_id, content, completed_at FROM tasks
             WHERE project_id = $1 ORDER BY position, id",
        )
        .bind(project_id)
        .fetch_all(&mut *conn)
        .await?;
        for (id, parent_id, content, completed_at) in here {
            let same = found.names.entry(content).or_default();
            same.push((id.clone(), parent_id));
            found.here.insert(id, completed_at);
        }
        let recorded: HashSet<_> = found.known.values().map(|known| known.id.clone()).collect();
        let trash: Vec<String> =
            sqlx::query_scalar("SELECT data FROM deleted_tasks WHERE project_id = $1")
                .bind(project_id)
                .fetch_all(conn)
                .await?;
        for data in trash {
            let deleted: Deleted =
                serde_json::from_str(&data).map_err(|error| anyhow::anyhow!(error))?;
            for task in deleted.tasks {
                if !recorded.contains(&task.id) {
                    *found.trash.entry(task.content).or_default() += 1;
                }
                found.trash_ids.insert(task.id);
            }
        }
        Ok(found)
    }

    /// Those that were matched by the same kind of source can't be something else.
    fn take_known(&mut self, by_id: bool) {
        let same_kind = self
            .known
            .iter()
            .filter(|(source, _)| source.starts_with("id:") == by_id);
        let ids: Vec<_> = same_kind.map(|(_, known)| known.id.clone()).collect();
        self.taken.extend(ids);
    }

    fn find(&mut self, source: &str, name: &str, parent: Option<&str>) -> Match {
        if let Some(Known { id, .. }) = self.known.get(source) {
            return match self.here.contains_key(id) {
                true => Match::Here(id.clone()),
                false => Match::Gone,
            };
        }
        let same = self.names.get(name).map(Vec::as_slice).unwrap_or_default();
        let free = || same.iter().filter(|(id, _)| !self.taken.contains(id));
        // It may have been put elsewhere in the project.
        let found = free()
            .find(|(_, above)| above.as_deref() == parent)
            .or_else(|| free().next())
            .map(|(id, _)| id.clone());
        if let Some(id) = found {
            self.taken.insert(id.clone());
            return Match::Here(id);
        }
        match self.trash.get_mut(name) {
            Some(left) if *left > 0 => {
                *left -= 1;
                Match::Gone
            }
            _ => Match::New,
        }
    }
}

/// Tells what a task is. That is its ID when the file has those, and otherwise
/// its name along with those that it is part of. `count` is for tasks with the same.
fn source_of(task: &ImportTask, path: &str, count: &mut HashMap<String, usize>) -> String {
    if let Some(id) = task.source.as_ref().filter(|id| id.len() <= 200) {
        return format!("id:{id}");
    }
    let count = count.entry(path.to_owned()).or_default();
    *count += 1;
    format!("name:{}", hex(&Sha256::digest(format!("{path}\n{count}"))))
}

/// A task of the import that is in the project now.
struct Placed {
    id: String,
    completed_at: Option<i64>,
}

/// Import everything, or nothing if there is a problem. What was imported before
/// stays as it is, apart from what was completed since, and with `update` also from
/// what changed in the other app. A preview tells what would happen to projects that
/// are here already.
pub async fn import(
    State(app): State<App>,
    user: User,
    Bulk(input, _turn): Bulk<Import>,
) -> Result<Json<Value>> {
    let count: usize = input.projects.iter().map(|p| p.tasks.len()).sum();
    let places: usize = input.projects.iter().map(|p| p.sections.len() + 1).sum();
    let tasks = || input.projects.iter().flat_map(|p| &p.tasks);
    let comments: usize = tasks().map(|task| task.comments.len()).sum();
    let done: usize = tasks().flat_map(|task| &task.done).map(Vec::len).sum();
    if count > MAX_TASKS
        || input.projects.len() > MAX_PROJECTS
        || places > MAX_PLACES
        || comments > MAX_COMMENTS
        || done > MAX_DONE
    {
        return Err(Error::bad("This is too much to import at once"));
    }
    let mut path_bytes = 0;
    crate::changes::set_brings_back();
    let mut tx = app.write().await?;
    let mut used = HashSet::new();
    let mut results = vec![];
    let mut changed = vec![];
    let (mut all_added, mut all_finished, mut all_updated) = (0, 0, 0);
    let mut labels = vec![];
    for label in input.label.iter().chain(&input.labels) {
        let label = tasks::clean_label(label)?;
        if !labels.contains(&label) {
            labels.push(label);
        }
    }
    if labels.len() > 20 {
        return Err(Error::bad("Choose at most 20 labels to add"));
    }
    let has_ids = tasks().any(|task| task.source.is_some());
    let mut elsewhere = match has_ids {
        true => reimport::load_elsewhere(&mut tx, &user.id).await?,
        false => HashMap::new(),
    };
    let (mut handled, mut told) = (0, Instant::now());
    let progress = input
        .progress
        .filter(|id| !input.preview && client_id(Some(id.clone())).is_ok());
    // By their ID in the file, over all projects.
    let mut became: HashMap<String, String> = HashMap::new();
    let mut waits_outside = vec![];
    let mut linked = vec![];
    // Those that this changes. What others wrote in the rest stays as it is.
    let mut written: HashSet<String> = HashSet::new();
    for project in input.projects {
        let file_id = project.id.clone();
        let start = handled;
        handled += project.tasks.len();
        let before = find_before(&mut tx, &user.id, &project, &used).await?;
        let own = before.as_ref().is_some_and(|before| before.own);
        let moved_here = !own
            && project.tasks.iter().any(|task| {
                let source = task.source.as_ref();
                source.is_some_and(|id| elsewhere.contains_key(&format!("id:{id}")))
            });
        if before.is_none() && !moved_here && input.preview {
            continue;
        }
        // Becomes the ID of the project, or of the first task for the inbox.
        let import_id = client_id(Some(project.id))?;
        if id_taken(&mut tx, "projects", &import_id).await? {
            continue;
        }
        let project_id = if let Some(before) = &before {
            before.project_id.clone()
        } else if project.inbox {
            projects::inbox_id(&mut tx, &user.id).await?
        } else {
            app.require_room_for_project(&mut tx, &user.id).await?;
            let name = clean_text(&project.name, "Project name", 120)?;
            let color = projects::clean_color(&project.color)?;
            projects::insert(
                &mut tx,
                import_id.clone(),
                &user.id,
                &name,
                color,
                &project.layout,
                false,
            )
            .await?;
            let image = project.image.filter(|_| !user.is_demo());
            look::restore(&mut tx, &import_id, project.look, image).await?;
            sqlx::query("UPDATE projects SET archived = $1 WHERE id = $2")
                .bind(project.archived as i64)
                .bind(&import_id)
                .execute(&mut *tx)
                .await?;
            let view = project.view.map(|view| Value::Object(view).to_string());
            sqlx::query("UPDATE project_members SET favorite = $1, view = COALESCE(CAST($2 AS TEXT), view) WHERE project_id = $3")
                .bind(project.favorite as i64)
                .bind(view.filter(|view| view.len() <= 1000))
                .bind(&import_id)
                .execute(&mut *tx)
                .await?;
            import_id.clone()
        };
        used.insert(project_id.clone());
        // All of it arrived before, also when the first one was deleted since.
        if project.inbox
            && (id_taken(&mut tx, "tasks", &import_id).await?
                || id_taken(&mut tx, "deleted_tasks", &import_id).await?)
        {
            continue;
        }
        if let Some(key) = project.key.as_ref().filter(|key| key.len() <= 200) {
            sqlx::query(
                "INSERT INTO imports (user_id, key, project_id, at) VALUES ($1, $2, $3, $4)
                 ON CONFLICT (user_id, key, project_id) DO UPDATE SET at = $4",
            )
            .bind(&user.id)
            .bind(key)
            .bind(&project_id)
            .bind(now())
            .execute(&mut *tx)
            .await?;
        }

        let reuse = project.inbox || before.is_some();
        // When adding to what is there, only those that something is added to.
        let mut sections: Vec<Option<String>> = vec![None; project.sections.len()];
        if before.is_none() {
            for (id, name) in sections.iter_mut().zip(&project.sections) {
                *id = Some(section(&mut tx, &project_id, name, reuse).await?);
            }
            for index in project.archived_sections.iter().filter(|_| !reuse) {
                sqlx::query("UPDATE sections SET archived = 1 WHERE id = $1")
                    .bind(sections.get(*index).cloned().flatten())
                    .execute(&mut *tx)
                    .await?;
            }
        }
        let section_names = project.sections.clone();
        let mut here: Option<Here> = None;
        let mut updated = 0;
        // Those that would come along when updating.
        let mut staying = HashSet::new();
        let mut matcher = match &before {
            Some(_) => Matcher::load(&mut tx, &project_id).await?,
            None => Matcher::default(),
        };
        matcher.take_known(project.tasks.iter().any(|task| task.source.is_some()));
        let mut position: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), 0) FROM tasks WHERE project_id = $1",
        )
        .bind(&project_id)
        .fetch_one(&mut *tx)
        .await?;
        let mut placed: Vec<Option<Placed>> = vec![];
        let mut paths: Vec<String> = vec![];
        let mut sources: Vec<String> = vec![];
        let mut counts = HashMap::new();
        let mut waits = vec![];
        let mut finished = vec![];
        let (mut added, mut open) = (0, 0);
        let mut known_as = vec![];
        for (index, item) in project.tasks.into_iter().enumerate() {
            known_as.push((item.source.clone(), item.has_link()));
            if let Some(id) = progress.as_ref().filter(|_| told.elapsed() >= TELL_EVERY) {
                app.hub.imported(&user.id, id, start + index);
                told = Instant::now();
            }
            let unknown = || Error::bad("Invalid import");
            let name = item.name().ok_or_else(unknown)?.to_owned();
            let above = match item.parent {
                Some(parent) => Some((paths.get(parent)).ok_or_else(unknown)?),
                None => None,
            };
            // Each has those of all that it is part of.
            path_bytes += above.map_or(0, |above| above.len()) + name.len();
            if path_bytes > MAX_PATH_BYTES {
                return Err(Error::bad("This is too much to import at once"));
            }
            let path = above.map_or(name.clone(), |above| format!("{above}\n{name}"));
            let source = source_of(&item, &path, &mut counts);
            paths.push(path);
            sources.push(source.clone());
            let there = There::new(
                &item.task,
                item.parent.map(|parent| sources[parent].clone()),
                item.section.and_then(|index| section_names.get(index)),
            );
            let parent = item.parent.and_then(|parent| placed[parent].as_ref());
            let done = item.completed_at.is_some();
            let parent_id = parent.map(|parent| parent.id.as_str());
            // Exports of this server have the IDs that tasks have here.
            // Where it was imported before, if that is another project.
            let other = match own || matcher.known.contains_key(&source) {
                true => None,
                false => find_elsewhere(&mut elsewhere, &source, &project_id),
            };
            let mut moved = false;
            if let Some(other) = other {
                let task = tasks::find(&mut tx, &user.id, &other.task_id).await.ok();
                // Someone else could have put it there already, or along with what it is part of.
                let is_here = task.as_ref().is_some_and(|t| t.project_id == project_id);
                moved = other.now_in.as_ref() == Some(&other.project_id);
                if let Some(mut task) = task {
                    let may_move = task.project_id == other.project_id;
                    updated += i64::from(moved);
                    let mut fits = is_here;
                    if !is_here && may_move && input.update {
                        let section_id = match item.section.filter(|_| parent.is_none()) {
                            Some(index) => Some(
                                section_at(
                                    &mut tx,
                                    &project_id,
                                    &mut sections,
                                    &section_names,
                                    index,
                                )
                                .await?,
                            ),
                            None => None,
                        };
                        let place = TaskInput {
                            project_id: Some(project_id.clone()),
                            section_id: Some(section_id),
                            parent_id: parent.map(|parent| Some(parent.id.clone())),
                            ..TaskInput::default()
                        };
                        // It could have too many levels for that.
                        fits = match place.apply(&mut tx, &user.id, &mut task).await {
                            Ok(()) => true,
                            Err(Error::Client(..)) => false,
                            Err(error) => return Err(error),
                        };
                        if fits {
                            position += 1;
                            tasks::save(&mut tx, &task).await?;
                            sqlx::query("UPDATE tasks SET position = $1 WHERE id = $2")
                                .bind(position)
                                .bind(&task.id)
                                .execute(&mut *tx)
                                .await?;
                            if task.completed_at.is_none() {
                                tasks::reopen_above(&mut tx, &task.id).await?;
                                open += 1;
                            }
                            changed.push(other.project_id.clone());
                        }
                    }
                    if !fits {
                        // Stays where it is, and isn't added again.
                        if moved && !input.update {
                            staying.insert(index);
                        }
                        placed.push(None);
                        continue;
                    }
                    sqlx::query("DELETE FROM imported_tasks WHERE project_id = $1 AND source = $2")
                        .bind(&other.project_id)
                        .bind(&source)
                        .execute(&mut *tx)
                        .await?;
                    let seen = other.seen.as_deref();
                    remember(&mut tx, &project_id, &source, &task.id, other.done, seen).await?;
                    matcher.here.insert(task.id.clone(), task.completed_at);
                    if here.is_none() {
                        here = Some(Here::load(&mut tx, &user.id, &project_id).await?);
                    }
                    if let Some(here) = &mut here {
                        here.add(&mut tx, task).await?;
                    }
                }
                // Without a task it was deleted, which `find` tells too.
                let (id, done, seen) = (other.task_id, other.done, other.seen);
                matcher
                    .known
                    .insert(source.clone(), Known { id, done, seen });
            }
            let itself = item.source.as_ref().filter(|_| own);
            let found = match itself {
                Some(id) if matcher.here.contains_key(id) => Match::Here(id.clone()),
                Some(id) if matcher.trash_ids.contains(id) => Match::Gone,
                Some(id) if id_taken(&mut tx, "tasks", id).await? => Match::Gone,
                Some(_) => Match::New,
                None if before.is_some() || matcher.known.contains_key(&source) => {
                    matcher.find(&source, &name, parent_id)
                }
                None => Match::New,
            };
            let known = matcher.known.get(&source);
            let was_done = known.map(|known| known.done);
            let seen = known.and_then(|known| known.seen.clone());
            if let Match::Here(id) = found {
                let mut completed_at = matcher.here[&id];
                let reopened = was_done == Some(true) && !done && completed_at.is_some();
                // What is done doesn't have to be kept up to date.
                let mut now_seen = None;
                if !own && !done && (completed_at.is_none() || reopened) {
                    if here.is_none() && seen.as_ref() != Some(&there.seen(None, &[])) {
                        here = Some(Here::load(&mut tx, &user.id, &project_id).await?);
                    }
                    let above = match (item.parent, parent) {
                        (Some(_), None) => None,
                        (_, parent) => Some(parent.map(|parent| parent.id.as_str())),
                    };
                    let fields = match &here {
                        Some(here) => here.compare(&id, &there, above, seen.as_deref()),
                        None => vec![],
                    };
                    let follows = item.parent.is_some_and(|parent| staying.contains(&parent))
                        && there.has_new_place(seen.as_deref());
                    if !moved && (reopened || follows || !fields.is_empty()) {
                        updated += 1;
                    }
                    if input.update {
                        if reopened {
                            sqlx::query(
                                "DELETE FROM completions WHERE task_id = $1 AND completed_at = $2",
                            )
                            .bind(&id)
                            .bind(completed_at)
                            .execute(&mut *tx)
                            .await?;
                            tasks::reopen_above(&mut tx, &id).await?;
                            completed_at = None;
                            matcher.here.insert(id.clone(), None);
                            open += 1;
                        }
                        let section_id = match item.section {
                            Some(index)
                                if parent.is_none() && fields.contains(&reimport::Field::Place) =>
                            {
                                Some(
                                    section_at(
                                        &mut tx,
                                        &project_id,
                                        &mut sections,
                                        &section_names,
                                        index,
                                    )
                                    .await?,
                                )
                            }
                            _ => None,
                        };
                        if fields.contains(&reimport::Field::Name)
                            || fields.contains(&reimport::Field::Description)
                        {
                            written.insert(id.clone());
                        }
                        if let Some(here) = &mut here {
                            let place = (above.flatten(), section_id);
                            here.update(&mut tx, &user.id, &id, &there, fields, place)
                                .await?;
                        }
                        now_seen = Some(there.seen_now(seen.as_deref(), above.is_some()));
                    }
                }
                if let (Some(at), None, false, false) =
                    (item.completed_at, completed_at, own, was_done == Some(true))
                {
                    let counts = item.done.as_ref().is_none_or(|done| !done.is_empty());
                    finished.push((id.clone(), happened_ever(Some(at)), counts));
                }
                // Without updating, it can still be opened again later.
                let done = done || (was_done == Some(true) && !input.update);
                if !own && (was_done != Some(done) || (now_seen.is_some() && now_seen != seen)) {
                    remember(
                        &mut tx,
                        &project_id,
                        &source,
                        &id,
                        done,
                        now_seen.as_deref(),
                    )
                    .await?;
                }
                placed.push(Some(Placed { id, completed_at }));
                continue;
            }
            if let Match::Gone = found {
                if !own && was_done != Some(done) {
                    remember(&mut tx, &project_id, &source, "", done, None).await?;
                }
                placed.push(None);
                continue;
            }
            let id = if added == 0 && project.inbox {
                import_id.clone()
            } else {
                new_id()
            };
            added += 1;
            open += usize::from(!done);
            position += 1;
            let mut task = Task::new(id, project_id.clone(), &user.id);
            task.position = position;
            task.created_at = happened_ever(item.task.at);
            task.completed_at = item.completed_at.map(|at| happened_ever(Some(at)));
            let mut fields = item.task;
            // What it is part of can be deeper by now.
            let parent = match parent {
                Some(parent) if matcher.here.contains_key(&parent.id) => {
                    let above = tasks::ids_above(&mut tx, &parent.id).await?.len();
                    (above < MAX_LEVELS).then_some(parent)
                }
                other => other,
            };
            if let Some(parent) = parent {
                fields.parent_id = Some(Some(parent.id.clone()));
            } else if let Some(index) = item.section {
                let id =
                    section_at(&mut tx, &project_id, &mut sections, &section_names, index).await?;
                fields.section_id = Some(Some(id));
            }
            if item.mine {
                fields.assignee_id = Some(Some(user.id.clone()));
            }
            let guest = item.guest_name;
            task.guest_name =
                guest.map(|name| name.chars().filter(|c| !c.is_control()).take(120).collect());
            if !labels.is_empty() {
                let all = fields.labels.get_or_insert_default();
                all.retain(|other| !labels.iter().any(|l| other.eq_ignore_ascii_case(l)));
                all.truncate(100 - labels.len());
                all.extend(labels.iter().cloned());
            }
            fields.apply(&mut tx, &user.id, &mut task).await?;
            tasks::insert(&mut tx, &task).await?;
            written.insert(task.id.clone());
            // Someone may have completed what this is part of.
            if !done && parent.is_some_and(|parent| parent.completed_at.is_some()) {
                tasks::reopen_above(&mut tx, &task.id).await?;
            }
            if project.key.is_some() {
                let seen = there.seen_now(None, item.parent.is_none() || parent.is_some());
                remember(&mut tx, &project_id, &source, &task.id, done, Some(&seen)).await?;
            }
            for comment in item.comments {
                sqlx::query(
                    "INSERT INTO comments (id, task_id, user_id, content, created_at)
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(new_id())
                .bind(&task.id)
                .bind(&user.id)
                .bind(clean_text(&comment.content, "Comment", 20_000)?)
                .bind(happened_ever(comment.at))
                .execute(&mut *tx)
                .await?;
            }
            // Subtasks that were completed along with a task don't count.
            let along = parent.is_some_and(|parent| {
                parent.completed_at.is_some() && parent.completed_at == task.completed_at
            });
            if let Some(done) = item.done {
                let mut was = task.clone();
                for ImportDone { at, due_date } in done {
                    was.due_date = due_date.filter(|date| tasks::parse_date(date).is_ok());
                    let at = happened_ever(Some(at));
                    tasks::insert_completion(&mut tx, &user.id, &was, at).await?;
                }
            } else if let (Some(at), false) = (task.completed_at, along) {
                tasks::insert_completion(&mut tx, &user.id, &task, at).await?;
            }
            waits.extend(item.waits_for.map(|other| (task.id.clone(), other)));
            waits_outside.extend(item.waits_outside.map(|other| (task.id.clone(), other)));
            placed.push(Some(Placed {
                id: task.id,
                completed_at: task.completed_at,
            }));
        }
        let waits: Vec<_> = waits
            .into_iter()
            .filter_map(|(id, other)| Some((id, placed.get(other)?.as_ref()?.id.clone())))
            .collect();
        waiting::wait_again(&mut tx, None, &waits).await?;
        for ((source, has_link), placed) in known_as.into_iter().zip(&placed) {
            let Some(Placed { id, .. }) = placed else {
                continue;
            };
            became.extend(source.map(|source| (source, id.clone())));
            linked.extend((has_link && written.contains(id)).then(|| id.clone()));
        }
        if open > 0 {
            app.require_room(&mut tx, &project_id, 0).await?;
        }
        // Subtasks first, as what still has something to do stays open.
        let mut completed = 0;
        for (id, at, counts) in finished.into_iter().rev() {
            if tasks::has_open_below(&mut tx, &id).await? {
                continue;
            }
            let task = tasks::find(&mut tx, &user.id, &id).await?.for_good();
            tasks::finish(&mut tx, &task, user.settings.now().date(), at).await?;
            if counts {
                tasks::insert_completion(&mut tx, &user.id, &task, at).await?;
            }
            completed += 1;
        }
        all_added += added;
        all_finished += completed;
        if input.update {
            all_updated += updated;
        }
        if before.is_some() || moved_here {
            let is_new = before.is_none();
            let (at, own) = before.map_or((None, false), |before| (before.at, before.own));
            results.push(json!({
                "id": file_id, "at": at, "own": own, "new": is_new,
                "added": added, "completed": completed, "updated": updated,
            }));
        }
        changed.push(project_id);
    }
    // Now that all of them are here.
    let waits: Vec<_> = waits_outside
        .into_iter()
        .filter_map(|(id, other)| Some((id, became.get(&other)?.clone())))
        .collect();
    waiting::wait_again(&mut tx, None, &waits).await?;
    let site = Some(app.config.public_url.as_str());
    tasks::relink_all(&mut tx, &linked, &became, site, Some(&user.id)).await?;
    let result = json!({ "tasks": all_added, "completed": all_finished, "updated": all_updated, "known": results });
    // Leaves everything as it was.
    if input.preview {
        return Ok(Json(result));
    }
    let action = match all_updated {
        0 => format!("Imported {all_added} tasks"),
        _ => format!("Imported {all_added} tasks and updated {all_updated}"),
    };
    audit::record(&mut tx, Area::Data, &user.id, &action).await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    changed.sort();
    changed.dedup();
    for project_id in changed {
        app.notify_project(&project_id).await?;
    }
    Ok(Json(result))
}

/// Remember what something in the file became, or that it is gone.
pub async fn remember(
    conn: &mut Conn,
    project_id: &str,
    source: &str,
    task_id: &str,
    done: bool,
    seen: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO imported_tasks (project_id, source, task_id, done, seen)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (project_id, source)
         DO UPDATE SET done = $4, seen = COALESCE($5, imported_tasks.seen)",
    )
    .bind(project_id)
    .bind(source)
    .bind(task_id)
    .bind(i64::from(done))
    .bind(seen)
    .execute(conn)
    .await?;
    Ok(())
}

/// Where a task was imported before, when that isn't this project.
fn find_elsewhere(
    elsewhere: &mut HashMap<String, Vec<Elsewhere>>,
    source: &str,
    project_id: &str,
) -> Option<Elsewhere> {
    let mut found = elsewhere.remove(source)?;
    // It belongs in both.
    if found.iter().any(|other| other.project_id == project_id) {
        return None;
    }
    let in_place = |other: &Elsewhere| other.now_in.as_ref() == Some(&other.project_id);
    let index = found.iter().position(in_place).unwrap_or(0);
    Some(found.swap_remove(index))
}

/// The section at a position in the file, which is added when it isn't here yet.
async fn section_at(
    conn: &mut Conn,
    project_id: &str,
    sections: &mut [Option<String>],
    names: &[String],
    index: usize,
) -> Result<String> {
    let unknown = || Error::bad("Invalid import");
    let place = sections.get_mut(index).ok_or_else(unknown)?;
    if place.is_none() {
        *place = Some(section(conn, project_id, &names[index], true).await?);
    }
    place.clone().ok_or_else(unknown)
}

/// Add a section, or find the one with this name. Tasks would be hidden in an archived one.
pub async fn section(conn: &mut Conn, project_id: &str, name: &str, reuse: bool) -> Result<String> {
    let name = clean_text(name, "Section name", 120)?;
    if reuse {
        let found: Option<String> = sqlx::query_scalar(
            "SELECT id FROM sections WHERE project_id = $1 AND name = $2 AND archived = 0
             ORDER BY position LIMIT 1",
        )
        .bind(project_id)
        .bind(&name)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(id) = found {
            return Ok(id);
        }
    }
    projects::insert_section(conn, new_id(), project_id, &name).await
}
