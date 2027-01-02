//! Tasks that wait until another one is done, which can be in another project.
//! Not everyone who sees a task has to see what it waits for. Those that wait
//! until a date need nothing from the server.

use std::collections::{BTreeSet, HashSet};

use crate::{
    changes::Change,
    db::Conn,
    error::Result,
    tasks::{self, Task, parse_date},
};

/// How many tasks can follow each other. All of them are looked at for each task
/// that waits, which takes forever when someone imports thousands in a row.
const MAX_CHAIN: i64 = 100;

/// Why a task can't wait for another one, if so. Its place may not be stored yet.
pub async fn problem(
    conn: &mut Conn,
    id: &str,
    parent_id: Option<&str>,
    waits_for: &str,
) -> Result<Option<&'static str>> {
    if !crate::db::id_taken(conn, "tasks", waits_for).await? {
        return Ok(Some("There is no such task to wait for"));
    }
    let is = |other: &String| other == id;
    if waits_for == id || tasks::ids_above(conn, waits_for).await?.iter().any(is) {
        return Ok(Some("A task can't wait for itself or its subtasks"));
    }
    if let Some(parent_id) = parent_id {
        let above = tasks::ids_above(conn, parent_id).await?;
        if above.iter().any(|above| above == waits_for) {
            return Ok(Some("A subtask can't wait for the task it is part of"));
        }
    }
    // A subtask is left out for as long as what it is part of waits.
    let chain: Vec<String> = sqlx::query_scalar(
        "WITH RECURSIVE chain (id, waits_for, parent_id) AS (
            SELECT id, waits_for, parent_id FROM tasks WHERE id = $1
            UNION SELECT next.id, next.waits_for, next.parent_id FROM tasks next
            JOIN chain ON next.id = chain.waits_for OR next.id = chain.parent_id
         ) SELECT id FROM chain LIMIT $2",
    )
    .bind(waits_for)
    .bind(MAX_CHAIN + 1)
    .fetch_all(conn)
    .await?;
    if chain.iter().any(is) {
        return Ok(Some("These tasks would wait for each other"));
    }
    if chain.len() as i64 > MAX_CHAIN {
        return Ok(Some("Too many tasks wait for one another in a row"));
    }
    Ok(None)
}

/// Stop waiting where that makes no sense anymore, now that a task along with
/// what is below it has another place.
pub async fn after_move(conn: &mut Conn, id: &str) -> Result<()> {
    let tree = tasks::tree("$1");
    let sql = format!(
        "SELECT id, parent_id, waits_for FROM tasks
         WHERE waits_for IS NOT NULL AND (id IN {tree} OR waits_for IN {tree})"
    );
    let waiting: Vec<(String, Option<String>, String)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    for (id, parent_id, waits_for) in waiting {
        let parent_id = parent_id.as_deref();
        if problem(conn, &id, parent_id, &waits_for).await?.is_some() {
            sqlx::query("UPDATE tasks SET waits_for = NULL WHERE id = $1")
                .bind(&id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Let go of what waits for a repeating task, which stays open when it is done.
/// Its subtasks keep waiting for each other, also the next time.
// Few tasks wait. PostgreSQL goes through all tasks of everyone unless it knows.
pub async fn release(conn: &mut Conn, id: &str) -> Result<()> {
    let tree = tasks::tree("$1");
    let sql = format!(
        "UPDATE tasks SET waits_for = NULL
             WHERE waits_for IS NOT NULL AND waits_for IN {tree} AND id NOT IN {tree}"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Tasks outside of this one that wait for it, or for something below it. As
/// pairs of what waits, and for what.
pub async fn outside(conn: &mut Conn, id: &str) -> Result<Vec<(String, String)>> {
    let tree = tasks::tree("$1");
    let sql = format!(
        "SELECT id, waits_for FROM tasks
             WHERE waits_for IS NOT NULL AND waits_for IN {tree} AND id NOT IN {tree}"
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(conn)
        .await?)
}

/// Make tasks wait for others again, as far as they still can and nobody chose
/// something else since. With a user, only those that this user has access to.
pub async fn wait_again(
    conn: &mut Conn,
    user_id: Option<&str>,
    pairs: &[(String, String)],
) -> Result<()> {
    let mut seen = HashSet::new();
    for (id, waits_for) in pairs {
        if !seen.insert(id) {
            continue;
        }
        if let Some(user_id) = user_id
            && (tasks::find(conn, user_id, id).await.is_err()
                || tasks::find(conn, user_id, waits_for).await.is_err())
        {
            continue;
        }
        let task: Option<(Option<String>,)> =
            sqlx::query_as("SELECT parent_id FROM tasks WHERE id = $1 AND waits_for IS NULL")
                .bind(id)
                .fetch_optional(&mut *conn)
                .await?;
        let Some((parent_id,)) = task else {
            continue;
        };
        if problem(conn, id, parent_id.as_deref(), waits_for)
            .await?
            .is_none()
        {
            sqlx::query("UPDATE tasks SET waits_for = $1 WHERE id = $2")
                .bind(waits_for)
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Until when the next occurrence of a repeating task waits: as long before its
/// date as this one did. Waiting past the date was for this time only.
pub fn moved_along(wait_until: Option<&str>, due: &str, next: &str) -> Option<String> {
    let [wait, due, next] = [wait_until?, due, next].map(|date| parse_date(date).ok());
    let (wait, due, next) = (wait?, due?, next?);
    let date = next
        .checked_sub_signed(due - wait)
        .filter(|_| wait <= due)?;
    Some(date.format("%Y-%m-%d").to_string())
}

/// Everything someone can see that waits or is in an archived section, along with
/// what is below it. The app
/// works this out by itself, this is for pages that only get what they show.
pub async fn hidden(conn: &mut Conn, user_id: &str, today: &str) -> Result<HashSet<String>> {
    let ids: Vec<String> = sqlx::query_scalar(
        "WITH RECURSIVE waiting (id) AS (
            SELECT t.id FROM tasks t
            JOIN project_members m ON m.project_id = t.project_id AND m.user_id = $1
            LEFT JOIN tasks other ON other.id = t.waits_for AND other.completed_at IS NULL
            LEFT JOIN sections s ON s.id = t.section_id
            WHERE s.archived = 1 OR (t.completed_at IS NULL
                AND (t.wait_until > $2 OR other.id IS NOT NULL))
            UNION SELECT child.id FROM tasks child JOIN waiting ON child.parent_id = waiting.id
         ) SELECT id FROM waiting",
    )
    .bind(user_id)
    .bind(today)
    .fetch_all(conn)
    .await?;
    Ok(ids.into_iter().collect())
}

/// How many to ask for at once.
const CHUNK: usize = 500;

fn places(count: usize) -> String {
    let places: Vec<String> = (1..=count).map(|n| format!("${n}")).collect();
    places.join(", ")
}

/// The open tasks that these wait for, as far as they aren't among these. So
/// those that the user has no access to.
pub async fn elsewhere(conn: &mut Conn, tasks: &[Task]) -> Result<Vec<String>> {
    let mut ids: BTreeSet<&str> = tasks
        .iter()
        .filter_map(|t| t.waits_for.as_deref())
        .collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    for task in tasks {
        ids.remove(task.id.as_str());
    }
    let ids: Vec<&str> = ids.into_iter().collect();
    let mut found = vec![];
    for ids in ids.chunks(CHUNK) {
        let sql = format!(
            "SELECT id FROM tasks WHERE completed_at IS NULL AND id IN ({}) ORDER BY id",
            places(ids.len())
        );
        let mut query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
        for id in ids {
            query = query.bind(*id);
        }
        found.extend(query.fetch_all(&mut *conn).await?);
    }
    Ok(found)
}

/// Who has to hear about these changes because of tasks in other projects, which
/// wait for what changed or did until now.
pub async fn affected(conn: &mut Conn, changes: &[Change]) -> Result<BTreeSet<String>> {
    let mut projects = BTreeSet::new();
    let mut touched = BTreeSet::new();
    let mut ids = vec![];
    for change in changes {
        let (before, after) = (change.before.as_ref(), change.after.as_ref());
        for task in [before, after].into_iter().flatten() {
            touched.insert(task.project_id.clone());
        }
        let (Some(before), Some(after)) = (before, after) else {
            continue;
        };
        if before.completed_at.is_some() != after.completed_at.is_some()
            || before.project_id != after.project_id
        {
            ids.push(&change.id);
        }
        if before.waits_for != after.waits_for {
            projects.insert(after.project_id.clone());
        }
    }
    // Everyone in the project itself hears about it anyway.
    if touched.len() < 2 {
        projects.clear();
    }
    for ids in ids.chunks(CHUNK) {
        let sql = format!(
            "SELECT DISTINCT project_id FROM tasks WHERE waits_for IN ({})",
            places(ids.len())
        );
        let mut query = sqlx::query_scalar(sqlx::AssertSqlSafe(sql));
        for id in ids {
            query = query.bind(*id);
        }
        let found: Vec<String> = query.fetch_all(&mut *conn).await?;
        projects.extend(
            found
                .into_iter()
                .filter(|id| touched.len() > 1 || !touched.contains(id)),
        );
    }
    let mut users = BTreeSet::new();
    for project in projects {
        users.extend(crate::projects::member_ids(conn, &project).await?);
    }
    Ok(users)
}
