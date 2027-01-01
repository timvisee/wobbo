//! Taking turns with a repeating task. The assignee is whose turn it is, and
//! completing the task passes it on to the next in the list.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    db::Conn,
    error::{Error, Result},
    projects::member_ids,
    tasks::tree,
};

/// User IDs in the order that they take turns. Either empty or at least two.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Turns(pub Vec<String>);

impl From<Option<String>> for Turns {
    fn from(text: Option<String>) -> Self {
        text.and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }
}

impl Turns {
    /// How it is stored.
    pub fn text(&self) -> Option<String> {
        (!self.0.is_empty()).then(|| json!(self.0).to_string())
    }

    /// Leave out who isn't in the project. Nobody takes turns alone.
    pub fn retain(&mut self, members: &[String]) {
        self.0.retain(|id| members.contains(id));
        if self.0.len() < 2 {
            self.0.clear();
        }
    }

    /// Who follows someone, or the first when they don't take turns. Skips who
    /// isn't active, they keep their place for when they come back.
    pub fn after(&self, current: Option<&str>, active: &[String]) -> Option<&String> {
        let at = self.0.iter().position(|id| Some(id.as_str()) == current);
        let (before, from) = self.0.split_at(at.map_or(0, |at| at + 1));
        from.iter().chain(before).find(|id| active.contains(id))
    }
}

/// Check turns that someone set up.
pub async fn check(conn: &mut Conn, project_id: &str, ids: Vec<String>) -> Result<Turns> {
    let members = member_ids(conn, project_id).await?;
    let mut seen = BTreeSet::new();
    let mut turns = Turns(ids);
    turns.0.retain(|id| seen.insert(id.clone()));
    if turns.0.iter().any(|id| !members.contains(id)) {
        return Err(Error::bad("Not everyone has access to the project"));
    }
    turns.retain(&members);
    Ok(turns)
}

/// Tasks that went to another project, only keep the turns of who is there too.
pub async fn after_move(conn: &mut Conn, id: &str, project_id: &str) -> Result<()> {
    let sql = format!(
        "SELECT id, turns FROM tasks WHERE turns IS NOT NULL AND id IN {}",
        tree("$1")
    );
    let tasks: Vec<(String, Option<String>)> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
    if tasks.is_empty() {
        return Ok(());
    }
    let members = member_ids(conn, project_id).await?;
    for (id, text) in tasks {
        let before = Turns::from(text);
        let mut turns = before.clone();
        turns.retain(&members);
        if turns != before {
            sqlx::query("UPDATE tasks SET turns = $1 WHERE id = $2")
                .bind(turns.text())
                .bind(id)
                .execute(&mut *conn)
                .await?;
        }
    }
    Ok(())
}

/// Someone is about to leave a project. Whoever is next takes over their turns.
pub async fn leave(conn: &mut Conn, project_id: &str, user_id: &str) -> Result<()> {
    let mut members = member_ids(conn, project_id).await?;
    members.retain(|id| id != user_id);
    let tasks: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, turns, assignee_id FROM tasks WHERE project_id = $1 AND turns IS NOT NULL",
    )
    .bind(project_id)
    .fetch_all(&mut *conn)
    .await?;
    for (id, text, mut assignee) in tasks {
        let mut turns = Turns::from(text);
        if assignee.as_deref() == Some(user_id) {
            assignee = turns.after(Some(user_id), &members).cloned();
        }
        turns.retain(&members);
        sqlx::query("UPDATE tasks SET turns = $1, assignee_id = $2 WHERE id = $3")
            .bind(turns.text())
            .bind(assignee)
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}
