//! Live updates. Clients keep a server-sent events stream open and reload their
//! state when told that something they can see has changed.

use std::{collections::HashSet, convert::Infallible, sync::Arc, time::Duration};

use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use tokio::sync::broadcast;
use tokio_stream::{Stream, StreamExt, wrappers::BroadcastStream};

use crate::{App, auth::User};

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

#[derive(Clone)]
pub struct Hub(broadcast::Sender<Change>);

impl Default for Hub {
    fn default() -> Self {
        Self(broadcast::channel(4096).0)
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

    pub fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.0.subscribe()
    }
}

pub async fn stream(
    State(app): State<App>,
    user: User,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let hub = app.hub.clone();
    let changes = BroadcastStream::new(hub.subscribe()).filter_map(move |message| match message {
        Ok(change) if !change.includes(&user.id) => None,
        Ok(Change::Users(_)) => Some(false),
        // When we missed messages, assume that one of them was for this user.
        Ok(Change::Everyone) | Err(_) => Some(true),
    });
    // All of them load everything again, so with many that shouldn't be at once.
    let changes = futures_util::StreamExt::then(changes, move |spread| {
        let clients = hub.0.receiver_count() as u64;
        async move {
            if spread {
                tokio::time::sleep(random_below(clients * 1000 / PER_SECOND)).await;
            }
            Ok(Event::default().data("changed"))
        }
    });
    // Firefox only sees that it is connected once something arrives. It loads what
    // changed just before that.
    let hello = futures_util::stream::iter([Ok(Event::default().comment("hello"))]);
    let changes = futures_util::StreamExt::chain(hello, changes);
    // End streams on shutdown, they would otherwise keep the server alive.
    let changes = futures_util::StreamExt::take_until(changes, app.shutdown.cancelled_owned());
    Sse::new(changes).keep_alive(KeepAlive::default())
}

/// A random duration of less than this many milliseconds, or none for a few.
fn random_below(max: u64) -> Duration {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).expect("system randomness is available");
    let random = u64::from_le_bytes(bytes);
    // So that it stays immediate for a household.
    Duration::from_millis(if max < 250 { 0 } else { random % max })
}
