//! Live updates. Clients keep a server-sent events stream open and reload their
//! state when told that something they can see has changed.

use std::{collections::HashSet, convert::Infallible, sync::Arc};

use axum::{
    extract::State,
    response::sse::{Event, KeepAlive, Sse},
};
use tokio::sync::broadcast;
use tokio_stream::{Stream, StreamExt, wrappers::BroadcastStream};

use crate::{App, auth::User};

/// Who can see something that changed.
pub type Change = Arc<HashSet<String>>;

#[derive(Clone)]
pub struct Hub(broadcast::Sender<Change>);

impl Default for Hub {
    fn default() -> Self {
        Self(broadcast::channel(256).0)
    }
}

impl Hub {
    pub fn notify(&self, users: impl IntoIterator<Item = String>) {
        // Fails when nobody is listening, which is fine.
        let _ = self.0.send(Arc::new(users.into_iter().collect()));
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.0.subscribe()
    }
}

pub async fn stream(
    State(app): State<App>,
    user: User,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let changes = BroadcastStream::new(app.hub.0.subscribe()).filter_map(move |message| {
        let relevant = match message {
            Ok(users) => users.contains(&user.id),
            // We missed messages, so assume one of them was for this user.
            Err(_) => true,
        };
        relevant.then(|| Ok(Event::default().data("changed")))
    });
    // End streams on shutdown, they would otherwise keep the server alive.
    let changes = futures_util::StreamExt::take_until(changes, app.shutdown.cancelled_owned());
    Sse::new(changes).keep_alive(KeepAlive::default())
}
