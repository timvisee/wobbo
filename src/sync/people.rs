//! Who people at the other side are here, for who has to do a task. The user tells
//! that, and only for people they share a project with.

use super::*;

pub(super) async fn save_person(
    conn: &mut Conn,
    sync_id: &str,
    id: &str,
    name: Option<String>,
    email: Option<String>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO sync_people (sync_id, remote_id, name, email) VALUES ($1, $2, $3, $4)
         ON CONFLICT (sync_id, remote_id) DO UPDATE SET name = $3, email = $4",
    )
    .bind(sync_id)
    .bind(id)
    .bind(name.or(email.clone()).unwrap_or("Someone".into()))
    .bind(email)
    .execute(conn)
    .await?;
    Ok(())
}

pub(super) async fn save_member(
    conn: &mut Conn,
    sync_id: &str,
    project: &str,
    person: &str,
    left: bool,
) -> Result<()> {
    let sql = match left {
        true => "DELETE FROM sync_members WHERE sync_id = $1 AND project = $2 AND person = $3",
        false => {
            "INSERT INTO sync_members (sync_id, project, person) VALUES ($1, $2, $3)
             ON CONFLICT (sync_id, project, person) DO NOTHING"
        }
    };
    sqlx::query(sql)
        .bind(sync_id)
        .bind(project)
        .bind(person)
        .execute(conn)
        .await?;
    Ok(())
}

/// The user for each person there that is known here, with who syncs.
pub(super) async fn linked_people(conn: &mut Conn, sync: &Sync) -> Result<HashMap<String, String>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT remote_id, user_id FROM sync_people WHERE sync_id = $1 AND user_id IS NOT NULL",
    )
    .bind(&sync.id)
    .fetch_all(conn)
    .await?;
    let mut people: HashMap<_, _> = rows.into_iter().collect();
    people.insert(sync.account_id.clone(), sync.user_id.clone());
    Ok(people)
}

#[derive(sqlx::FromRow)]
struct Row {
    remote_id: String,
    name: String,
    email: Option<String>,
    user_id: Option<String>,
}

/// Those who are in the projects that are synced, except for the user.
pub(super) async fn show(conn: &mut Conn, sync: &Sync) -> Result<Vec<Value>> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT p.remote_id, p.name, p.email, p.user_id FROM sync_people p
         WHERE p.sync_id = $1 AND p.remote_id <> $2 AND EXISTS
            (SELECT 1 FROM sync_members m
             JOIN sync_projects o ON o.sync_id = m.sync_id AND o.remote_id = m.project
             WHERE m.sync_id = p.sync_id AND m.person = p.remote_id AND o.included = 1)
         ORDER BY p.name, p.remote_id",
    )
    .bind(&sync.id)
    .bind(&sync.account_id)
    .fetch_all(&mut *conn)
    .await?;
    let shared: Vec<(String, String)> = sqlx::query_as(
        "SELECT m.person, o.project_id FROM sync_members m
         JOIN sync_projects o ON o.sync_id = m.sync_id AND o.remote_id = m.project
         WHERE m.sync_id = $1 AND o.included = 1 AND o.project_id IS NOT NULL
         ORDER BY o.name, o.project_id",
    )
    .bind(&sync.id)
    .fetch_all(&mut *conn)
    .await?;
    let known = known_here(conn, &sync.user_id).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let projects = shared.iter().filter(|(person, _)| *person == row.remote_id);
            let projects: Vec<_> = projects.map(|(_, project)| project).collect();
            let email = row.email.as_deref().map(str::to_lowercase);
            let same = known
                .iter()
                .find(|(id, address)| *id != sync.user_id && Some(address.to_lowercase()) == email);
            json!({ "id": row.remote_id, "name": row.name, "email": row.email,
                "user_id": row.user_id, "projects": projects,
                "suggested": same.map(|(id, _)| id) })
        })
        .collect())
}

/// People with whom the user shares a project here, and their address.
async fn known_here(conn: &mut Conn, user_id: &str) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT DISTINCT u.id, u.email FROM users u
         JOIN project_members o ON o.user_id = u.id
         JOIN project_members m ON m.project_id = o.project_id AND m.user_id = $1",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?)
}

impl App {
    /// Link people there to those with the same account or address here. Only those
    /// who are in the same project on both sides, and not whom the user chose.
    pub(super) async fn link_people(&self, sync: &Sync) -> Result<BTreeSet<String>> {
        let find = "SELECT DISTINCT p.remote_id, u.id,
                CASE WHEN a.id IS NULL THEN 1 ELSE 0 END AS by_address
             FROM sync_people p
             JOIN sync_members m ON m.sync_id = p.sync_id AND m.person = p.remote_id
             JOIN sync_projects o ON o.sync_id = m.sync_id AND o.remote_id = m.project
                AND o.included = 1
             JOIN project_members h ON h.project_id = o.project_id
             JOIN users u ON u.id = h.user_id AND u.disabled = 0
             LEFT JOIN account_syncs a ON a.user_id = u.id AND a.account_id = p.remote_id
                AND a.address IS NULL AND $4 = 0
             WHERE p.sync_id = $1 AND p.user_id IS NULL AND p.chosen = 0
                AND p.remote_id <> $2 AND u.id <> $3
                AND (a.id IS NOT NULL OR LOWER(u.email) = LOWER(p.email))
                AND NOT EXISTS (SELECT 1 FROM sync_people q
                    WHERE q.sync_id = p.sync_id AND q.user_id = u.id)
             ORDER BY by_address, p.remote_id, u.id";
        let query = || {
            sqlx::query_as::<_, (String, String, i64)>(find)
                .bind(&sync.id)
                .bind(&sync.account_id)
                .bind(&sync.user_id)
                .bind(i64::from(sync.address.is_some()))
        };
        let mut changed = BTreeSet::new();
        // Most of the time there is nobody.
        if query().fetch_all(&self.db).await?.is_empty() {
            return Ok(changed);
        }
        let Some(mut tx) = self.write_sync(sync).await? else {
            return Ok(changed);
        };
        let (mut there, mut here) = (HashSet::new(), HashSet::new());
        for (person, user_id, _) in query().fetch_all(&mut *tx).await? {
            if there.contains(&person) || here.contains(&user_id) {
                continue;
            }
            sqlx::query(
                "UPDATE sync_people SET user_id = $1 WHERE sync_id = $2 AND remote_id = $3",
            )
            .bind(&user_id)
            .bind(&sync.id)
            .bind(&person)
            .execute(&mut *tx)
            .await?;
            changed.extend(take_over(&mut tx, sync, &person, &user_id).await?);
            there.insert(person);
            here.insert(user_id);
        }
        tx.commit().await?;
        Ok(changed)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    /// The person there.
    id: String,
    /// Who that is here, or nobody.
    user_id: Option<String>,
}

pub async fn link(
    State(app): State<App>,
    user: User,
    Json(input): Json<Link>,
) -> Result<StatusCode> {
    let mut tx = app.write().await?;
    let sync = find(&mut tx, &user.id).await?;
    let sync = sync.ok_or_else(Error::not_found)?;
    if let Some(id) = &input.user_id {
        let known = known_here(&mut tx, &user.id).await?;
        // The user is their own account there.
        if *id == user.id || !known.iter().any(|(known, _)| known == id) {
            return Err(Error::bad("You don't share a project with this person"));
        }
        // One person there each, as we wouldn't know which one to choose.
        sqlx::query("UPDATE sync_people SET user_id = NULL WHERE sync_id = $1 AND user_id = $2")
            .bind(&sync.id)
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }
    let done = sqlx::query(
        "UPDATE sync_people SET user_id = $1, chosen = 1 WHERE sync_id = $2 AND remote_id = $3
            AND remote_id <> $4",
    )
    .bind(&input.user_id)
    .bind(&sync.id)
    .bind(&input.id)
    .bind(&sync.account_id)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(Error::not_found());
    }
    let mut changed = BTreeSet::new();
    if let Some(id) = &input.user_id {
        changes::set_sync(&sync.id);
        changed = take_over(&mut tx, &sync, &input.id, id).await?;
    }
    tx.commit().await?;
    for id in changed {
        app.notify_project(&id).await?;
    }
    app.syncs.wake.notify_one();
    Ok(StatusCode::NO_CONTENT)
}

/// Bring the tasks that they already have to the side where nobody has them.
async fn take_over(
    conn: &mut Conn,
    sync: &Sync,
    person: &str,
    user_id: &str,
) -> Result<BTreeSet<String>> {
    let rows: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT s.remote_id, s.task_id, s.base, s.seen FROM sync_tasks s
         JOIN tasks t ON t.id = s.task_id
         WHERE s.sync_id = $1 AND t.completed_at IS NULL
            AND (t.assignee_id IS NULL OR t.assignee_id = $2)",
    )
    .bind(&sync.id)
    .bind(user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut changed = BTreeSet::new();
    for (remote_id, task_id, base, seen) in rows {
        let base = read_base(&base);
        let theirs = base.assignee.as_deref() == Some(person);
        if base.gone || (!theirs && base.assignee.is_some()) {
            continue;
        }
        let Ok(mut task) = tasks::find(conn, &sync.user_id, &task_id).await else {
            continue;
        };
        if theirs && task.assignee_id.is_none() && sync.is_here() {
            let is_member = projects::require_member(conn, user_id, &task.project_id).await;
            if is_member.is_ok() {
                task.assignee_id = Some(user_id.to_owned());
                tasks::save(conn, &task).await?;
                let seen = seen.and_then(|seen| serde_json::from_str::<Ours>(&seen).ok());
                if let Some(mut seen) = seen {
                    seen.assignee = task.assignee_id.clone();
                    there::set_seen(conn, &sync.id, &remote_id, &seen).await?;
                }
                changed.insert(task.project_id);
            }
        } else if !theirs && task.assignee_id.is_some() && sync.direction != "here" {
            let seen = seen.and_then(|seen| serde_json::from_str::<Ours>(&seen).ok());
            if let Some(mut seen) = seen {
                seen.assignee = None;
                there::set_seen(conn, &sync.id, &remote_id, &seen).await?;
                there::requeue(conn, &sync.id, &task_id, now()).await?;
            }
        }
    }
    Ok(changed)
}
