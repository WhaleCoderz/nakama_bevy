//! Realtime stream events against a live Nakama server; run with
//! `cargo xtask itest`. Only server code joins users to streams, so the tests
//! drive the `clientrpc.stream_*` RPCs of the test module over the socket
//! (the session id exists only there).

mod common;

use common::{connected_socket, next_event, no_event, unique};
use nakama_client::realtime::{StreamData, StreamPresenceEvent};
use nakama_client::{Protocol, RealtimeEvent, Session, Socket};
use std::time::Duration;
use tokio::sync::broadcast::Receiver;

/// The stream mode the test module's RPCs use.
const MODE: i32 = 100;

/// How long a test waits to be sure an event does not arrive.
const QUIET: Duration = Duration::from_secs(2);

/// A user with a connected socket, subscribed to its events from the start.
struct Member {
    session: Session,
    socket: Socket,
    events: Receiver<RealtimeEvent>,
}

async fn member(protocol: Protocol) -> Member {
    let (_client, session, socket) = connected_socket(protocol).await;
    let events = socket.events();
    Member {
        session,
        socket,
        events,
    }
}

impl Member {
    /// Joins this user's session to stream `label`.
    async fn join(&self, label: &str, hidden: bool) {
        let payload = format!(r#"{{"label":"{label}","hidden":{hidden}}}"#);
        self.socket
            .rpc("clientrpc.stream_join", &payload, "")
            .await
            .expect("stream_join failed");
    }

    /// Sends `data` to stream `label` from the server runtime.
    async fn send(&self, label: &str, data: &str, reliable: bool) {
        let payload = format!(r#"{{"label":"{label}","data":"{data}","reliable":{reliable}}}"#);
        self.socket
            .rpc("clientrpc.stream_send", &payload, "")
            .await
            .expect("stream_send failed");
    }

    /// The next `StreamPresence` whose joins include `user_id`.
    async fn presence_joined(&mut self, user_id: &str) -> StreamPresenceEvent {
        next_event(&mut self.events, |event| match event {
            RealtimeEvent::StreamPresence(p) if p.joins.iter().any(|j| j.user_id == user_id) => {
                Some(p)
            }
            _ => None,
        })
        .await
    }
}

/// A joins a new stream, then B does; A sees B join.
async fn second_member_joins(protocol: Protocol) {
    let label = unique("stream");
    let mut a = member(protocol).await;
    let b = member(protocol).await;
    let (a_id, b_id) = (a.session.user_id(), b.session.user_id());
    a.join(&label, false).await;
    // The server reports a joiner's own join to it; drain A's first.
    a.presence_joined(&a_id).await;

    b.join(&label, false).await;

    let event = a.presence_joined(&b_id).await;
    let stream = event.stream.expect("StreamPresenceEvent.stream is set");
    assert_eq!(stream.mode, MODE);
    assert_eq!(stream.label, label);
    assert_eq!(stream.subject, "");
    assert_eq!(stream.subcontext, "");
    let joins: Vec<&str> = event.joins.iter().map(|j| &*j.user_id).collect();
    assert_eq!(joins, [b_id.as_str()]);
    assert!(event.leaves.is_empty());
}

/// A joins a new stream; the server sends "hello" to it and A receives it.
async fn server_send_reaches_member(protocol: Protocol) {
    let label = unique("stream");
    let mut a = member(protocol).await;
    a.join(&label, false).await;

    a.send(&label, "hello", true).await;

    let data: StreamData = next_event(&mut a.events, |event| match event {
        RealtimeEvent::StreamData(d) => Some(d),
        _ => None,
    })
    .await;
    let stream = data.stream.expect("StreamData.stream is set");
    assert_eq!(stream.mode, MODE);
    assert_eq!(stream.label, label);
    assert_eq!(data.data, "hello");
    assert!(data.reliable);
    assert_eq!(data.sender, None);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn second_member_raises_stream_presence() {
    second_member_joins(Protocol::Protobuf).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn stream_send_delivers_data() {
    server_send_reaches_member(Protocol::Protobuf).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn hidden_join_raises_no_presence() {
    let label = unique("stream");
    let mut a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let a_id = a.session.user_id();
    a.join(&label, false).await;
    a.presence_joined(&a_id).await;

    b.join(&label, true).await;

    no_event(&mut a.events, QUIET, |event| match event {
        RealtimeEvent::StreamPresence(p) => Some(p),
        _ => None,
    })
    .await;
    // The hidden member still receives the stream's data.
    b.send(&label, "hi", false).await;
    let data = next_event(&mut b.events, |event| match event {
        RealtimeEvent::StreamData(d) => Some(d),
        _ => None,
    })
    .await;
    assert_eq!(data.data, "hi");
    assert!(!data.reliable);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn json_stream_round_trip() {
    second_member_joins(Protocol::Json).await;
    server_send_reaches_member(Protocol::Json).await;
}
