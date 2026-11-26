//! Forwards the client's session-refresh broadcasts as Bevy messages.

use bevy::prelude::*;
use nakama_client::Session;
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

/// Sent whenever the client refreshes its session, automatically or on request.
#[derive(Message, Clone)]
pub struct SessionRefreshed {
    /// The refreshed session.
    pub session: Session,
}

#[derive(Resource)]
pub(crate) struct SessionRefreshReceiver(Receiver<Session>);

impl SessionRefreshReceiver {
    pub(crate) fn new(receiver: Receiver<Session>) -> Self {
        Self(receiver)
    }
}

pub(crate) fn forward_session_refreshed(
    mut receiver: ResMut<SessionRefreshReceiver>,
    mut messages: MessageWriter<SessionRefreshed>,
) {
    loop {
        match receiver.0.try_recv() {
            Ok(session) => {
                messages.write(SessionRefreshed { session });
            }
            Err(TryRecvError::Lagged(skipped)) => {
                warn!("missed {skipped} session refresh notifications");
            }
            Err(TryRecvError::Empty | TryRecvError::Closed) => break,
        }
    }
}
