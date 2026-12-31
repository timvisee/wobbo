//! Live updates. Clients keep a server-sent events stream open and reload their
//! state when told that something they can see has changed.

use std::{collections::HashSet, convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use futures_util::{Stream, StreamExt, stream};
use tokio::sync::broadcast::{self, error::RecvError};

use crate::{App, auth::User, error::Result};

/// Who can see something that changed.
#[derive(Clone)]
pub enum Change {
    Users(Arc<HashSet<String>>),
    Everyone,
}

impl Change {
    pub fn includes(&self, user_id: &str) -> bool {
        match self {
            Self::Users(users) => users.contains(user_id),
            Self::Everyone => true,
        }
    }
}

/// How many clients to tell per second about something that is for everyone.
const PER_SECOND: u64 = 200;
/// The same for something in a project of many people. They have more to load.
const MEMBERS_PER_SECOND: u64 = 40;

/// How far an import is, for whoever started it.
#[derive(Clone)]
struct Progress {
    user_id: String,
    /// What the client called it.
    id: String,
    done: usize,
}

#[derive(Clone)]
pub struct Hub(broadcast::Sender<Change>, broadcast::Sender<Progress>);

impl Default for Hub {
    fn default() -> Self {
        Self(broadcast::channel(4096).0, broadcast::channel(256).0)
    }
}

impl Hub {
    pub fn notify(&self, users: impl IntoIterator<Item = String>) {
        // Fails when nobody is listening, which is fine.
        let _ = self
            .0
            .send(Change::Users(Arc::new(users.into_iter().collect())));
    }

    pub fn notify_everyone(&self) {
        let _ = self.0.send(Change::Everyone);
    }

    pub fn imported(&self, user_id: &str, id: &str, done: usize) {
        let _ = self.1.send(Progress {
            user_id: user_id.to_owned(),
            id: id.to_owned(),
            done,
        });
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.0.subscribe()
    }
}

pub async fn stream(
    State(app): State<App>,
    user: User,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let guard = app.guests.stream(&format!("user {}", user.id))?;
    let open = app.opened(&user.id);
    let progress = StreamExt::map(progress(&app.hub, user.id.clone()), |(id, done)| {
        Ok(Event::default()
            .event("import")
            .data(format!("{id} {done}")))
    });
    let changes = StreamExt::map(messages(app.hub.clone(), user.id), move |()| {
        // Counts for as long as this is open.
        let _open = (&guard, &open);
        Ok(Event::default().data("changed"))
    });
    let changes = stream::select(changes, progress);
    // Firefox only sees that it is connected once something arrives. It loads what
    // changed just before that.
    let hello = stream::iter([Ok(Event::default().comment("hello"))]);
    let changes = StreamExt::chain(hello, changes);
    // End streams on shutdown, they would otherwise keep the server alive.
    let changes = StreamExt::take_until(changes, app.shutdown.cancelled_owned());
    Ok(Sse::new(changes).keep_alive(KeepAlive::default()))
}

/// Whenever something changed for this user.
fn messages(hub: Hub, user_id: String) -> impl Stream<Item = ()> {
    let receiver = hub.subscribe();
    stream::unfold(receiver, move |mut receiver| {
        let (hub, user_id) = (hub.clone(), user_id.clone());
        async move {
            let within = loop {
                match receiver.recv().await {
                    Ok(change) if !change.includes(&user_id) => {}
                    Ok(Change::Users(users)) => {
                        // Not all of them have to be connected.
                        match users.len().min(hub.0.receiver_count()) as u64 {
                            0..50 => break 0,
                            members => break members * 1000 / MEMBERS_PER_SECOND,
                        }
                    }
                    // When we missed messages, assume that one of them was for this user.
                    Ok(Change::Everyone) | Err(RecvError::Lagged(_)) => {
                        break hub.0.receiver_count() as u64 * 1000 / PER_SECOND;
                    }
                    Err(RecvError::Closed) => return None,
                }
            };
            // All of them load everything again, so with many that shouldn't be at once.
            // It stays immediate for a household.
            if within >= 250 {
                tokio::time::sleep(random_below(within)).await;
                // Loading everything covers what happened meanwhile too.
                receiver = receiver.resubscribe();
            }
            Some(((), receiver))
        }
    })
}

/// How far the imports of this user are.
fn progress(hub: &Hub, user_id: String) -> impl Stream<Item = (String, usize)> + use<> {
    stream::unfold(hub.1.subscribe(), move |mut receiver| {
        let user_id = user_id.clone();
        async move {
            loop {
                match receiver.recv().await {
                    Ok(progress) if progress.user_id == user_id => {
                        return Some(((progress.id, progress.done), receiver));
                    }
                    // Missing some is fine, as more follow.
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return None,
                }
            }
        }
    })
}

/// A random duration of less than this many milliseconds.
fn random_below(max: u64) -> Duration {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).expect("system randomness is available");
    Duration::from_millis(u64::from_le_bytes(bytes) % max)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many messages someone gets about changes that follow each other quickly.
    async fn received(members: usize, changes: usize) -> usize {
        let hub = Hub::default();
        let messages = messages(hub.clone(), "0".into());
        let _others: Vec<_> = (1..members).map(|_| hub.subscribe()).collect();
        for _ in 0..changes {
            hub.notify((0..members).map(|id| id.to_string()));
            hub.notify(["someone else".to_owned()]);
        }
        let mut messages = std::pin::pin!(messages);
        let mut count = 0;
        let wait = Duration::from_secs(10);
        while tokio::time::timeout(wait, messages.next()).await.is_ok() {
            count += 1;
        }
        count
    }

    #[tokio::test(start_paused = true)]
    async fn joins_messages_for_many_people() {
        assert_eq!(received(3, 4).await, 4);
        assert_eq!(received(200, 4).await, 1);
    }

    #[tokio::test]
    async fn tells_only_who_imports_how_far_it_is() {
        let hub = Hub::default();
        let mut progress = std::pin::pin!(progress(&hub, "anna".into()));
        hub.imported("ben", "a", 5);
        hub.imported("anna", "b", 7);
        assert_eq!(progress.next().await, Some(("b".into(), 7)));
    }

    #[tokio::test(start_paused = true)]
    async fn tells_about_what_changes_after() {
        let hub = Hub::default();
        let mut messages = std::pin::pin!(messages(hub.clone(), "0".into()));
        let _others: Vec<_> = (0..200).map(|_| hub.subscribe()).collect();
        for _ in 0..3 {
            hub.notify((0..200).map(|id| id.to_string()));
            assert_eq!(messages.next().await, Some(()));
        }
    }
}
