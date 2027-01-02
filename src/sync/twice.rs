//! When people share a project at the other app, they want to share it here too. Who
//! starts to sync it joins the project that is here already, instead of getting one of
//! their own. For those who have it twice anyway, there is a way to merge them.

use super::*;

/// A project here that someone else keeps in sync with the same one there.
#[derive(sqlx::FromRow)]
pub(super) struct Shared {
    pub project_id: String,
    pub name: String,
    pub owner_id: String,
    pub owner: String,
    sync_id: String,
    account_id: String,
    created_at: i64,
    /// Whether it's the same as there, without open tasks that are only here. Those who
    /// join can see comments and completed ones that are.
    same: i64,
}

impl Shared {
    pub fn is_same(&self) -> bool {
        self.same != 0
    }
}

/// How long ago it may have been synced, to trust that they still have it there.
const RECENT_MS: i64 = DAY_MS;

/// The project of someone else for one at the other app, if the user has it there
/// too. That is certain, as both used their own key. `people` are the accounts there
/// that we just heard are in it. Not for other Wobbo servers, which can say anything.
pub(super) async fn of_others(
    conn: &mut Conn,
    user_id: &str,
    account_id: &str,
    remote_id: &str,
    people: &HashSet<String>,
) -> Result<Option<Shared>> {
    // Only what is their own, as others can't invite someone either.
    let found: Vec<Shared> = sqlx::query_as(
        "SELECT p.id AS project_id, p.name, u.id AS owner_id, u.name AS owner,
            s.id AS sync_id, s.account_id, s.created_at,
            CASE WHEN s.synced_at >= $3 AND s.problem IS NULL AND NOT EXISTS
                (SELECT 1 FROM tasks t WHERE t.project_id = p.id AND t.completed_at IS NULL
                    AND NOT EXISTS (SELECT 1 FROM sync_tasks k
                        WHERE k.sync_id = s.id AND k.task_id = t.id)
                    AND NOT EXISTS (SELECT 1 FROM sync_queue q
                        WHERE q.sync_id = s.id AND q.task_id = t.id))
                THEN 1 ELSE 0 END AS same
         FROM sync_projects o
         JOIN account_syncs s ON s.id = o.sync_id
         JOIN projects p ON p.id = o.project_id AND p.owner_id = s.user_id
         JOIN users u ON u.id = s.user_id
         WHERE o.remote_id = $1 AND o.included = 1 AND s.address IS NULL AND s.state = 'on'
            AND s.user_id <> $2 AND u.disabled = 0 AND p.is_inbox = 0 AND p.archived = 0
            AND NOT EXISTS (SELECT 1 FROM project_members m
                WHERE m.project_id = p.id AND m.user_id = $2)
            AND NOT EXISTS (SELECT 1 FROM left_projects l
                WHERE l.project_id = p.id AND l.user_id = $2)
         ORDER BY s.created_at, s.id",
    )
    .bind(remote_id)
    .bind(user_id)
    .bind(now() - RECENT_MS)
    .fetch_all(&mut *conn)
    .await?;
    for shared in found {
        let is_in_it = shared.account_id == account_id
            || people.contains(&shared.account_id)
            || is_member_there(conn, user_id, remote_id, &shared, account_id).await?;
        if is_in_it {
            return Ok(Some(shared));
        }
    }
    Ok(None)
}

/// Whether one of both syncs knows that the other is in the project there.
async fn is_member_there(
    conn: &mut Conn,
    user_id: &str,
    remote_id: &str,
    shared: &Shared,
    account_id: &str,
) -> Result<bool> {
    let known: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sync_members m WHERE m.project = $1 AND
            ((m.sync_id = $2 AND m.person = $3) OR (m.person = $4
                AND m.sync_id IN (SELECT id FROM account_syncs WHERE user_id = $5)))",
    )
    .bind(remote_id)
    .bind(&shared.sync_id)
    .bind(account_id)
    .bind(&shared.account_id)
    .bind(user_id)
    .fetch_one(conn)
    .await?;
    Ok(known > 0)
}

/// Who is in each project there, except for those who left.
pub(super) fn people_in(answer: &Answer) -> HashMap<String, HashSet<String>> {
    let mut all: HashMap<String, HashSet<String>> = HashMap::new();
    for member in answer.members.iter().filter(|member| !member.deleted) {
        if let (Some(project), Some(person)) = (&member.set.project, &member.set.person) {
            let people = all.entry(project.clone()).or_default();
            people.insert(person.clone());
        }
    }
    all
}

/// They share it there, so they do here too.
pub(super) async fn join(conn: &mut Conn, project_id: &str, user_id: &str) -> Result<()> {
    projects::add_member(conn, project_id, user_id).await?;
    notices::joined(conn, project_id, user_id).await?;
    let action = "Joined a project that they also share at another app";
    audit::record(conn, Area::Sharing, user_id, action).await
}

/// Someone else has it too, but it can't be shared without asking, as more is in it
/// than there. So ask the owner.
pub(super) async fn ask_to_share(conn: &mut Conn, shared: &Shared, user_id: &str) -> Result<()> {
    let name: String = sqlx::query_scalar("SELECT name FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_one(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM notices WHERE user_id = $1 AND kind = 'same' AND project_id = $2 AND actor_id = $3")
        .bind(&shared.owner_id)
        .bind(&shared.project_id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?;
    let new = notices::New {
        user_id: &shared.owner_id,
        kind: "same",
        project_id: Some(&shared.project_id),
        actor_id: Some(user_id),
        actor: Some(&name),
        ..Default::default()
    };
    notices::add(conn, new).await
}

/// A project of the user that is the same as one of someone else.
#[derive(Serialize, sqlx::FromRow)]
pub struct Double {
    pub project_id: String,
    other_id: String,
    /// What the other is called, and who it is of.
    name: String,
    pub owner: String,
}

/// The projects of this user that they can merge into one of someone else.
pub async fn find_doubles(conn: &mut Conn, user_id: &str) -> Result<Vec<Double>> {
    let mut found: Vec<Double> = sqlx::query_as(
        "SELECT DISTINCT y.id AS project_id, x.id AS other_id, x.name, u.name AS owner
         FROM imports i
         JOIN projects y ON y.id = i.project_id AND y.owner_id = $1
            AND y.is_inbox = 0 AND y.archived = 0
         JOIN imports j ON j.key = i.key AND j.project_id <> i.project_id
         JOIN projects x ON x.id = j.project_id AND x.owner_id <> $1
            AND x.is_inbox = 0 AND x.archived = 0
         JOIN project_members m ON m.project_id = x.id AND m.user_id = $1
         JOIN users u ON u.id = x.owner_id
         WHERE i.user_id = $1 AND i.key LIKE 'csv:%'
         ORDER BY y.id, x.id",
    )
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    // Those that they aren't in yet. Who started last is asked, and not both. Only when
    // their own sync is recent, as they can have been removed there since.
    let mine: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT DISTINCT o.remote_id, o.project_id, s.account_id, s.created_at
         FROM account_syncs s
         JOIN sync_projects o ON o.sync_id = s.id AND o.included = 1
         JOIN projects p ON p.id = o.project_id AND p.owner_id = s.user_id
            AND p.is_inbox = 0 AND p.archived = 0
         JOIN sync_projects t ON t.remote_id = o.remote_id AND t.sync_id <> s.id
            AND t.included = 1 AND t.project_id <> o.project_id
         WHERE s.user_id = $1 AND s.address IS NULL
            AND s.state = 'on' AND s.problem IS NULL AND s.synced_at >= $2
         ORDER BY o.project_id",
    )
    .bind(user_id)
    .bind(now() - RECENT_MS)
    .fetch_all(&mut *conn)
    .await?;
    for (remote_id, project_id, account_id, created_at) in mine {
        if found.iter().any(|double| double.project_id == project_id) {
            continue;
        }
        let other = of_others(conn, user_id, &account_id, &remote_id, &HashSet::new()).await?;
        if let Some(other) = other
            && other.is_same()
            && other.created_at < created_at
        {
            found.push(Double {
                project_id,
                other_id: other.project_id,
                name: other.name,
                owner: other.owner,
            });
        }
    }
    if !found.is_empty() {
        let kept: Vec<(String, String)> =
            sqlx::query_as("SELECT project_id, other_id FROM kept_projects WHERE user_id = $1")
                .bind(user_id)
                .fetch_all(conn)
                .await?;
        found.retain(|double| {
            !kept
                .iter()
                .any(|(id, other)| *id == double.project_id && *other == double.other_id)
        });
    }
    found.sort_by(|a, b| (&a.name, &a.project_id).cmp(&(&b.name, &b.project_id)));
    Ok(found)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    /// The one of the user, which goes to the archive.
    project_id: String,
    into: String,
    /// Only tell what would happen.
    #[serde(default)]
    preview: bool,
}

/// What merging does, by number of tasks.
#[derive(Default, Serialize)]
pub struct Merged {
    /// Only in the project of the user, so these move.
    moved: usize,
    /// In both.
    same: usize,
    /// Not in the other anymore, so these stay in the archive.
    left: usize,
    comments: u64,
}

async fn require_double(conn: &mut Conn, user_id: &str, id: &str, other: &str) -> Result<Double> {
    let mut doubles = find_doubles(conn, user_id).await?.into_iter();
    doubles
        .find(|double| double.project_id == id && double.other_id == other)
        .ok_or_else(|| Error::bad("These aren't the same project anymore"))
}

/// Keep both, and don't ask again.
pub async fn keep(
    State(app): State<App>,
    user: User,
    Json(input): Json<Merge>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    require_double(&mut tx, &user.id, &input.project_id, &input.into).await?;
    sqlx::query(
        "INSERT INTO kept_projects (user_id, project_id, other_id) VALUES ($1, $2, $3)
         ON CONFLICT (user_id, project_id, other_id) DO NOTHING",
    )
    .bind(&user.id)
    .bind(&input.project_id)
    .bind(&input.into)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    app.hub.notify([user.id]);
    Ok(StatusCode::NO_CONTENT)
}

/// Move what is only in a project of the user to the same one of someone else, and
/// archive the rest. Nothing is deleted, and the other doesn't change otherwise.
pub async fn merge(
    State(app): State<App>,
    user: User,
    Json(input): Json<Merge>,
) -> Result<Json<Merged>> {
    app.require_open()?;
    let (from, into) = (input.project_id.as_str(), input.into.as_str());
    let mut tx = app.write().await?;
    require_double(&mut tx, &user.id, from, into).await?;
    if projects::require_member(&mut tx, &user.id, into)
        .await
        .is_err()
    {
        join(&mut tx, into, &user.id).await?;
    }
    check(&mut tx, from, into).await?;
    let merged = Merging::new(&mut tx, &user.id, from, into)
        .await?
        .run(&app, &mut tx)
        .await?;
    if input.preview {
        // Leaves everything as it was.
        drop(tx);
        return Ok(Json(merged));
    }
    let action = "Merged a project into the same one of someone else";
    audit::record(&mut tx, Area::Data, &user.id, action).await?;
    tx.commit().await?;
    app.notify_project(from).await?;
    app.notify_project(into).await?;
    app.syncs.wake.notify_one();
    Ok(Json(merged))
}

/// Whether nobody loses something, and nothing is on its way to the other app.
async fn check(conn: &mut Conn, from: &str, into: &str) -> Result<()> {
    let missing: Vec<String> = sqlx::query_scalar(
        "SELECT u.name FROM project_members m JOIN users u ON u.id = m.user_id
         WHERE m.project_id = $1 AND m.user_id NOT IN
            (SELECT user_id FROM project_members WHERE project_id = $2)
         ORDER BY u.name",
    )
    .bind(from)
    .bind(into)
    .fetch_all(&mut *conn)
    .await?;
    if !missing.is_empty() {
        let names = missing.join(", ");
        return Err(Error::bad(format!(
            "Your project is also shared with {names}. Share the other one with them first"
        )));
    }
    let sending: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM account_syncs s JOIN sync_projects o ON o.sync_id = s.id
         WHERE o.included = 1 AND o.project_id IN ($1, $2) AND s.state = 'on' AND s.failures < 5
            AND (s.sending IS NOT NULL
                OR EXISTS (SELECT 1 FROM sync_new n WHERE n.sync_id = s.id))",
    )
    .bind(from)
    .bind(into)
    .fetch_one(conn)
    .await?;
    if sending > 0 {
        return Err(Error::bad(
            "This is being synced right now. Try again in a minute",
        ));
    }
    Ok(())
}

struct Merging<'a> {
    user_id: &'a str,
    from: &'a str,
    into: &'a str,
    /// Tasks that are in both, with the other one if that still exists.
    same: HashMap<String, Option<String>>,
}

/// What each task in a project was elsewhere.
async fn sources(conn: &mut Conn, project_id: &str) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT source, task_id FROM imported_tasks WHERE project_id = $1
         UNION SELECT 'id:' || k.remote_id, k.task_id FROM sync_tasks k
            JOIN tasks t ON t.id = k.task_id
            JOIN account_syncs s ON s.id = k.sync_id AND s.address IS NULL
            WHERE t.project_id = $1",
    )
    .bind(project_id)
    .fetch_all(conn)
    .await?)
}

impl<'a> Merging<'a> {
    async fn new(conn: &mut Conn, user_id: &'a str, from: &'a str, into: &'a str) -> Result<Self> {
        let others: HashMap<String, String> = sources(conn, into).await?.into_iter().collect();
        let there: HashSet<String> =
            sqlx::query_scalar("SELECT id FROM tasks WHERE project_id = $1")
                .bind(into)
                .fetch_all(&mut *conn)
                .await?
                .into_iter()
                .collect();
        let mut same: HashMap<String, Option<String>> = HashMap::new();
        for (source, id) in sources(conn, from).await? {
            if let Some(other) = others.get(&source) {
                let other = Some(other.clone()).filter(|other| there.contains(other));
                let known = same.entry(id).or_default();
                *known = known.take().or(other);
            }
        }
        Ok(Self {
            user_id,
            from,
            into,
            same,
        })
    }

    async fn run(self, app: &App, conn: &mut Conn) -> Result<Merged> {
        let mut tasks = tasks::load_project(conn, self.user_id, self.from).await?;
        tasks.sort_by_key(|task| task.position);
        let (same, mine): (Vec<Task>, Vec<Task>) = tasks
            .into_iter()
            .partition(|task| self.same.contains_key(&task.id));
        let open = mine.iter().filter(|task| task.completed_at.is_none());
        app.require_room(conn, self.into, open.count()).await?;
        let sections = self.sections(conn, &mine).await?;
        self.take(conn, &same, &mine, &sections).await?;
        let comments = self.comments(conn).await?;
        let became = self.same.iter();
        let became = became.filter_map(|(id, other)| Some((id.clone(), other.clone()?)));
        let became: HashMap<String, String> = became.collect();
        let mut ids: Vec<String> = mine.iter().map(|task| task.id.clone()).collect();
        ids.extend(became.values().cloned());
        tasks::relink_all(conn, &ids, &became, None, None).await?;
        self.remember(conn, &mine).await?;
        self.move_syncs(conn, &sections).await?;
        self.archive(conn).await?;
        let left = same.iter().filter(|task| self.same[&task.id].is_none());
        let left = left.count();
        Ok(Merged {
            moved: mine.len(),
            same: same.len() - left,
            left,
            comments,
        })
    }

    /// The same sections there, which are added for tasks that need them.
    async fn sections(&self, conn: &mut Conn, mine: &[Task]) -> Result<HashMap<String, String>> {
        let load =
            "SELECT id, name, archived FROM sections WHERE project_id = $1 ORDER BY position, id";
        let others: Vec<(String, String, i64)> = sqlx::query_as(load)
            .bind(self.into)
            .fetch_all(&mut *conn)
            .await?;
        let ours: Vec<(String, String, i64)> = sqlx::query_as(load)
            .bind(self.from)
            .fetch_all(&mut *conn)
            .await?;
        // The name can differ for those that are synced.
        let synced: Vec<(String, String)> = sqlx::query_as(
            "SELECT a.section_id, b.section_id FROM sync_sections a
             JOIN sections s ON s.id = a.section_id AND s.project_id = $1
             JOIN sync_sections b ON b.remote_id = a.remote_id
             JOIN sections o ON o.id = b.section_id AND o.project_id = $2",
        )
        .bind(self.from)
        .bind(self.into)
        .fetch_all(&mut *conn)
        .await?;
        let synced: HashMap<String, String> = synced.into_iter().collect();
        let mut sections = HashMap::new();
        for (id, name, archived) in ours {
            // Tasks don't come back from the archive, or disappear in it.
            let same = others
                .iter()
                .find(|(_, other, other_archived)| *other == name && *other_archived == archived);
            let other = if let Some(other) = synced.get(&id) {
                other.clone()
            } else if let Some((other, ..)) = same {
                other.clone()
            } else if mine.iter().any(|t| t.section_id.as_ref() == Some(&id)) {
                let new = new_id();
                sqlx::query(
                    "INSERT INTO sections (id, project_id, name, archived, position)
                     SELECT $1, $2, $3, $4, COALESCE(MAX(position), 0) + 1 FROM sections
                     WHERE project_id = $2",
                )
                .bind(&new)
                .bind(self.into)
                .bind(&name)
                .bind(archived)
                .execute(&mut *conn)
                .await?;
                new
            } else {
                continue;
            };
            sections.insert(id, other);
        }
        Ok(sections)
    }

    /// Move the tasks that are only in the project of the user.
    async fn take(
        &self,
        conn: &mut Conn,
        same: &[Task],
        mine: &[Task],
        sections: &HashMap<String, String>,
    ) -> Result<()> {
        let moving: HashSet<&String> = mine.iter().map(|task| &task.id).collect();
        // Moving a task takes along what is in it.
        for task in same {
            if task
                .parent_id
                .as_ref()
                .is_some_and(|id| moving.contains(id))
            {
                sqlx::query("UPDATE tasks SET parent_id = NULL WHERE id = $1")
                    .bind(&task.id)
                    .execute(&mut *conn)
                    .await?;
            }
        }
        let last: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position), 0) FROM tasks WHERE project_id = $1",
        )
        .bind(self.into)
        .fetch_one(&mut *conn)
        .await?;
        for (index, task) in mine.iter().enumerate() {
            sqlx::query("UPDATE tasks SET position = $1 WHERE id = $2")
                .bind(last + 1 + index as i64)
                .bind(&task.id)
                .execute(&mut *conn)
                .await?;
            if task
                .parent_id
                .as_ref()
                .is_some_and(|id| moving.contains(id))
            {
                continue;
            }
            let other = |id: &Option<String>| self.same.get(id.as_ref()?).cloned().flatten();
            let mut parent = other(&task.parent_id);
            // It would open that again, or not be seen.
            if let Some(id) = &parent
                && task.completed_at.is_none()
                && tasks::find(conn, self.user_id, id)
                    .await?
                    .completed_at
                    .is_some()
            {
                parent = None;
            }
            let section = task.section_id.as_ref().and_then(|id| sections.get(id));
            let place = |parent: Option<String>| TaskInput {
                project_id: Some(self.into.to_owned()),
                section_id: parent.is_none().then(|| section.cloned()),
                parent_id: parent.map(Some),
                ..TaskInput::default()
            };
            let mut moved = tasks::find(conn, self.user_id, &task.id).await?;
            // Such as when it would be too deep in others.
            if place(parent)
                .apply(conn, self.user_id, &mut moved)
                .await
                .is_err()
            {
                moved = tasks::find(conn, self.user_id, &task.id).await?;
                place(None).apply(conn, self.user_id, &mut moved).await?;
            }
            tasks::save(conn, &moved).await?;
        }
        // What they wait for may have moved later, or is another one now.
        for task in mine {
            let Some(id) = &task.waits_for else { continue };
            let id = match self.same.get(id) {
                Some(other) => other.as_ref(),
                None => Some(id),
            };
            sqlx::query("UPDATE tasks SET waits_for = $1 WHERE id = $2 AND completed_at IS NULL")
                .bind(id)
                .bind(&task.id)
                .execute(&mut *conn)
                .await?;
        }
        // Tasks in other projects wait for the one that stays.
        for (id, other) in &self.same {
            for (task, _) in crate::waiting::outside(conn, id).await? {
                let sql = "UPDATE tasks SET waits_for = NULL WHERE id = $1 AND waits_for = $2";
                let freed = sqlx::query(sql)
                    .bind(&task)
                    .bind(id)
                    .execute(&mut *conn)
                    .await?;
                if let (Some(other), true) = (other, freed.rows_affected() > 0) {
                    crate::waiting::wait_again(conn, None, &[(task, other.clone())]).await?;
                }
            }
        }
        Ok(())
    }

    /// Comments that aren't on the other one yet.
    async fn comments(&self, conn: &mut Conn) -> Result<u64> {
        let mut moved = 0;
        for (id, other) in &self.same {
            let Some(other) = other else { continue };
            let done = sqlx::query(
                "UPDATE comments SET task_id = $1 WHERE task_id = $2 AND NOT EXISTS
                    (SELECT 1 FROM comments o WHERE o.task_id = $1 AND o.content = comments.content)
                 AND NOT EXISTS (SELECT 1 FROM sync_comments a
                    JOIN sync_comments b ON b.remote_id = a.remote_id AND b.comment_id <> a.comment_id
                    JOIN comments o ON o.id = b.comment_id AND o.task_id = $1
                    WHERE a.comment_id = comments.id)",
            )
            .bind(other)
            .bind(id)
            .execute(&mut *conn)
            .await?;
            moved += done.rows_affected();
        }
        Ok(moved)
    }

    /// What was imported goes to the other project from now on.
    async fn remember(&self, conn: &mut Conn, mine: &[Task]) -> Result<()> {
        let mut by_task: HashMap<String, Vec<String>> = HashMap::new();
        let all = [
            sources(conn, self.from).await?,
            sources(conn, self.into).await?,
        ];
        for (source, id) in all.into_iter().flatten() {
            by_task.entry(id).or_default().push(source);
        }
        for task in mine {
            for source in by_task.get(&task.id).into_iter().flatten() {
                let done = task.completed_at.is_some();
                import::remember(conn, self.into, source, &task.id, done, None).await?;
            }
        }
        sqlx::query(
            "INSERT INTO imports (user_id, key, project_id, at)
             SELECT i.user_id, i.key, $2, $3 FROM imports i WHERE i.project_id = $1
             ON CONFLICT (user_id, key, project_id) DO NOTHING",
        )
        .bind(self.from)
        .bind(self.into)
        .bind(now())
        .execute(&mut *conn)
        .await?;
        for sql in [
            "DELETE FROM imports WHERE project_id = $1",
            "DELETE FROM imported_tasks WHERE project_id = $1",
        ] {
            sqlx::query(sql).bind(self.from).execute(&mut *conn).await?;
        }
        // It came from there, so it isn't new when someone takes it out of the archive.
        let key = format!("csv:merged:{}", self.from);
        remember_import(conn, self.user_id, &key, self.from).await
    }

    /// Those who sync the project of the user go on with the other.
    async fn move_syncs(&self, conn: &mut Conn, sections: &HashMap<String, String>) -> Result<()> {
        let ids: Vec<String> =
            sqlx::query_scalar("SELECT sync_id FROM sync_projects WHERE project_id = $1")
                .bind(self.from)
                .fetch_all(&mut *conn)
                .await?;
        for id in ids {
            let known: Vec<(String, String)> = sqlx::query_as(
                "SELECT k.remote_id, k.task_id FROM sync_tasks k JOIN tasks t ON t.id = k.task_id
                 WHERE k.sync_id = $1 AND t.project_id IN ($2, $3)",
            )
            .bind(&id)
            .bind(self.from)
            .bind(self.into)
            .fetch_all(&mut *conn)
            .await?;
            for (remote_id, task_id) in known {
                let task_id = match self.same.get(&task_id) {
                    Some(None) => {
                        sqlx::query("DELETE FROM sync_tasks WHERE sync_id = $1 AND remote_id = $2")
                            .bind(&id)
                            .bind(&remote_id)
                            .execute(&mut *conn)
                            .await?;
                        continue;
                    }
                    Some(Some(other)) => other,
                    None => &task_id,
                };
                // Start to compare from here on.
                sqlx::query(
                    "UPDATE sync_tasks SET task_id = $1, seen = NULL
                     WHERE sync_id = $2 AND remote_id = $3",
                )
                .bind(task_id)
                .bind(&id)
                .bind(&remote_id)
                .execute(&mut *conn)
                .await?;
            }
            for (ours, other) in sections {
                sqlx::query(
                    "UPDATE sync_sections SET section_id = $1 WHERE sync_id = $2 AND section_id = $3",
                )
                .bind(other)
                .bind(&id)
                .bind(ours)
                .execute(&mut *conn)
                .await?;
            }
            // Those without a counterpart are found again when it's loaded.
            sqlx::query(
                "DELETE FROM sync_sections WHERE sync_id = $1 AND section_id IN
                    (SELECT id FROM sections WHERE project_id = $2)",
            )
            .bind(&id)
            .bind(self.from)
            .execute(&mut *conn)
            .await?;
            sqlx::query(
                "DELETE FROM sync_queue WHERE sync_id = $1 AND task_id IN
                    (SELECT id FROM tasks WHERE project_id = $2)",
            )
            .bind(&id)
            .bind(self.from)
            .execute(&mut *conn)
            .await?;
            sqlx::query(
                "UPDATE account_syncs SET version = version + 1, next_at = $1,
                    reload = CASE WHEN cursor IS NULL THEN 0 ELSE 1 END WHERE id = $2",
            )
            .bind(now())
            .bind(&id)
            .execute(&mut *conn)
            .await?;
        }
        sqlx::query("UPDATE sync_projects SET project_id = $1 WHERE project_id = $2")
            .bind(self.into)
            .bind(self.from)
            .execute(conn)
            .await?;
        Ok(())
    }

    /// Everything that is left can be found back, and the other takes its place.
    async fn archive(&self, conn: &mut Conn) -> Result<()> {
        let name: String = sqlx::query_scalar("SELECT name FROM projects WHERE id = $1")
            .bind(self.from)
            .fetch_one(&mut *conn)
            .await?;
        let name: String = name.chars().take(100).collect();
        sqlx::query("UPDATE projects SET archived = 1, name = $1 WHERE id = $2")
            .bind(format!("{} (merged)", name.trim_end()))
            .bind(self.from)
            .execute(&mut *conn)
            .await?;
        let (position, favorite): (i64, i64) = sqlx::query_as(
            "SELECT position, favorite FROM project_members WHERE project_id = $1 AND user_id = $2",
        )
        .bind(self.from)
        .bind(self.user_id)
        .fetch_one(&mut *conn)
        .await?;
        sqlx::query(
            "UPDATE project_members SET position = $1, favorite = CASE WHEN $2 = 1 THEN 1
                ELSE favorite END WHERE project_id = $3 AND user_id = $4",
        )
        .bind(position)
        .bind(favorite)
        .bind(self.into)
        .bind(self.user_id)
        .execute(&mut *conn)
        .await?;
        self.keep_own(conn).await
    }

    /// The name, color and look that they chose for only themselves, unless the other has those too.
    async fn keep_own(&self, conn: &mut Conn) -> Result<()> {
        // Without others, the look of the project is the one that they chose.
        let alone = sqlx::query(
            "UPDATE project_members SET own_look = (SELECT look FROM projects WHERE id = $1)
             WHERE project_id = $1 AND user_id = $2 AND own_look IS NULL
                AND (SELECT COUNT(*) FROM project_members WHERE project_id = $1) = 1
                AND (SELECT look FROM projects WHERE id = $1) IS NOT NULL
                AND (SELECT own_look FROM project_members WHERE project_id = $3 AND user_id = $2)
                    IS NULL",
        )
        .bind(self.from)
        .bind(self.user_id)
        .bind(self.into)
        .execute(&mut *conn)
        .await?;
        if alone.rows_affected() > 0 {
            sqlx::query("UPDATE projects SET look = NULL WHERE id = $1")
                .bind(self.from)
                .execute(&mut *conn)
                .await?;
            sqlx::query("UPDATE project_images SET user_id = $1 WHERE project_id = $2")
                .bind(self.user_id)
                .bind(self.from)
                .execute(&mut *conn)
                .await?;
        }
        sqlx::query(
            "UPDATE project_images SET project_id = $1 WHERE project_id = $2 AND user_id = $3
                AND EXISTS (SELECT 1 FROM project_members WHERE project_id = $1 AND user_id = $3
                    AND own_look IS NULL)",
        )
        .bind(self.into)
        .bind(self.from)
        .bind(self.user_id)
        .execute(&mut *conn)
        .await?;
        sqlx::query(
            "UPDATE project_members SET
                own_name = COALESCE(own_name, (SELECT m.own_name FROM project_members m
                    WHERE m.project_id = $1 AND m.user_id = $2)),
                own_color = COALESCE(own_color, (SELECT m.own_color FROM project_members m
                    WHERE m.project_id = $1 AND m.user_id = $2)),
                own_look = COALESCE(own_look, (SELECT m.own_look FROM project_members m
                    WHERE m.project_id = $1 AND m.user_id = $2))
             WHERE project_id = $3 AND user_id = $2",
        )
        .bind(self.from)
        .bind(self.user_id)
        .bind(self.into)
        .execute(&mut *conn)
        .await?;
        // The picture is at the other now, and its name says that it was merged.
        sqlx::query(
            "UPDATE project_members SET own_name = NULL, own_color = NULL, own_look = NULL
             WHERE project_id = $1 AND user_id = $2",
        )
        .bind(self.from)
        .bind(self.user_id)
        .execute(&mut *conn)
        .await?;
        sqlx::query("DELETE FROM project_images WHERE project_id = $1 AND user_id = $2")
            .bind(self.from)
            .bind(self.user_id)
            .execute(conn)
            .await?;
        Ok(())
    }
}
