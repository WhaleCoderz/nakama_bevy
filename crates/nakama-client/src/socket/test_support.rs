//! Fixtures shared by the socket's unit tests: a client, a socket on the fake
//! transport and the helpers to build envelopes.

use super::*;
use crate::client::fixtures::{
    FAR_FUTURE, REFRESH_PATH, client, path, refresh_response, session_expiring_in,
};
use crate::realtime::envelope::Message;
use crate::testing::{FakeHttpTransport, FakeSocketTransport, json_response};
use crate::{Client, Session};

pub(super) struct Fixture {
    pub(super) http: Arc<FakeHttpTransport>,
    pub(super) fake: Arc<FakeSocketTransport>,
    /// Keeps the client's runtime, and so the driver, alive.
    pub(super) client: Client,
    pub(super) socket: Socket,
    /// Subscribed before any connect, so it sees every event.
    pub(super) events: broadcast::Receiver<RealtimeEvent>,
}

pub(super) fn fixture() -> Fixture {
    fixture_with(SocketConfig::default())
}

pub(super) fn fixture_with(config: SocketConfig) -> Fixture {
    let http = FakeHttpTransport::new(|request| match path(request).as_str() {
        REFRESH_PATH => json_response(200, refresh_response()),
        _ => json_response(404, serde_json::json!({"code": 5, "message": "not found"})),
    });
    let fake = FakeSocketTransport::new(config.protocol);
    let client = client(&http);
    let socket = client.create_socket_with_transport(config, fake.clone());
    let events = socket.events();
    Fixture {
        http,
        fake,
        client,
        socket,
        events,
    }
}

/// A session that needs no refresh.
pub(super) fn session() -> Session {
    session_expiring_in(3600, FAR_FUTURE)
}

pub(super) fn envelope(cid: &str, message: Message) -> Envelope {
    Envelope {
        cid: cid.into(),
        message: Some(message),
    }
}
