//! Who we sync with: an app with a translator, or another Wobbo server.

use serde_json::Value;

use super::{
    Base, Failure, Sync,
    format::{Answer, Task},
    new_uuid,
    peer::Peer,
    there::{Command, Reply, Written},
    todoist,
};
use crate::{
    App,
    auth::{Settings, User},
    delivery,
    error::Result,
};

pub enum Remote {
    Todoist,
    Wobbo(Peer),
}

impl App {
    pub(super) async fn remote(&self, sync: &Sync) -> Result<Remote> {
        let Some(address) = sync.address.clone() else {
            return Ok(Remote::Todoist);
        };
        let mut conn = self.db.acquire().await?;
        let user = User::find(&mut conn, &sync.user_id).await?;
        let is_admin = user.is_some_and(|user| user.is_admin.0);
        let local = delivery::allows_local(self, is_admin);
        Ok(Remote::Wobbo(Peer { address, local }))
    }
}

impl Remote {
    /// What changed since the cursor, or everything.
    pub async fn ask(
        &self,
        app: &App,
        token: &str,
        cursor: Option<&str>,
        settings: &Settings,
    ) -> Result<Answer, Failure> {
        match self {
            Self::Todoist => todoist::ask(app, token, cursor, settings).await,
            Self::Wobbo(peer) => peer.ask(app, token, cursor).await,
        }
    }

    /// Do these commands, which each have an ID to not do them twice.
    pub async fn send(&self, app: &App, token: &str, commands: &[Value]) -> Result<Reply, Failure> {
        if commands.is_empty() {
            return Ok(Reply::default());
        }
        match self {
            Self::Todoist => todoist::send(app, token, commands).await,
            Self::Wobbo(peer) => peer.send(app, token, commands).await,
        }
    }

    /// How to refer to something new until we hear its ID.
    pub fn temporary(&self, id: &str) -> String {
        match self {
            Self::Todoist => new_uuid(),
            Self::Wobbo(_) => id.to_owned(),
        }
    }

    pub fn add_project(&self, temp: &str, name: &str, color: &str, layout: &str) -> Command {
        match self {
            Self::Todoist => todoist::add_project(temp, name, color, layout),
            Self::Wobbo(_) => Peer::add_project(temp, name, color, layout),
        }
    }

    pub fn add_section(&self, temp: &str, name: &str, project: &str) -> Command {
        match self {
            Self::Todoist => todoist::add_section(temp, name, project),
            Self::Wobbo(_) => Peer::add_section(temp, name, project),
        }
    }

    pub fn add_comment(&self, temp: &str, task: &str, text: &str, at: i64) -> Command {
        match self {
            Self::Todoist => todoist::add_comment(temp, task, text),
            Self::Wobbo(_) => Peer::add_comment(temp, task, text, at),
        }
    }

    pub fn delete_task(&self, id: &str) -> Command {
        match self {
            Self::Todoist => todoist::delete_task(id),
            Self::Wobbo(_) => Peer::delete_task(id),
        }
    }

    /// Also changes the task to what we should hear back.
    pub fn add_task(&self, temp: &str, base: &mut Base, created_at: i64) -> Command {
        match self {
            Self::Todoist => todoist::add_task(temp, base),
            Self::Wobbo(_) => Peer::add_task(temp, base, created_at),
        }
    }

    /// Change these fields, for which `base` has the new values. That becomes what we
    /// should hear back.
    pub fn change_task(&self, id: &str, set: &Task, before: &Base, base: &mut Base) -> Written {
        match self {
            Self::Todoist => todoist::change_task(id, set, before, base),
            Self::Wobbo(_) => Peer::change_task(id, set),
        }
    }
}
