//! Helpers for the integration tests that talk to a live Nakama server.

#![allow(dead_code)] // each test binary uses a different subset

use nakama_client::realtime::UserPresence;
use nakama_client::{
    AuthOptions, Client, ClientConfig, Error, GrpcCode, Protocol, RealtimeEvent, Session, Socket,
    SocketConfig,
};
use std::fmt::Debug;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast::{self, error::TryRecvError};

/// A client for the server at `NAKAMA_HOST`:`NAKAMA_PORT` (default
/// `127.0.0.1:7350`) using the `defaultkey` server key.
pub fn client() -> Client {
    let host = std::env::var("NAKAMA_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = std::env::var("NAKAMA_PORT").map_or(7350, |port| {
        port.parse().expect("NAKAMA_PORT must be a port number")
    });
    let config = ClientConfig {
        server_key: "defaultkey".to_owned(),
        host,
        port,
        ..ClientConfig::default()
    };
    Client::new(config).expect("failed to build client")
}

/// A value unique to this call, at least 10 characters long, so it is valid
/// as a device id (10–128 chars) and a custom id (6–128 chars).
pub fn unique(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before 1970")
        .as_nanos();
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{nanos}-{count}")
}

/// A session for a freshly created device account.
pub async fn device_session(client: &Client) -> Session {
    client
        .authenticate_device(&unique("device"), AuthOptions::default())
        .await
        .expect("device authentication failed")
}

/// Asserts an `Error::Api` with exactly this HTTP `status` and gRPC `code`,
/// as the live server answers. A broken header or body gets another answer.
pub fn assert_api_error<T: Debug>(result: Result<T, Error>, status: u16, code: GrpcCode) {
    match result {
        Err(Error::Api {
            status: got_status,
            code: got_code,
            ..
        }) if got_status == status && got_code == code => {}
        other => panic!("expected Error::Api {{ {status}, {code:?} }}, got {other:?}"),
    }
}

/// Like [`assert_api_error`], and also pins the message. Use it where the
/// status and code alone are ambiguous: Nakama answers a rejected credential,
/// a rejected session and a wrong server key all with 401 Unauthenticated.
pub fn assert_api_error_message<T: Debug>(
    result: Result<T, Error>,
    status: u16,
    code: GrpcCode,
    message: &str,
) {
    match result {
        Err(Error::Api {
            status: got_status,
            code: got_code,
            message: got_message,
        }) if got_status == status && got_code == code && got_message == message => {}
        other => panic!("expected Error::Api {{ {status}, {code:?}, {message:?} }}, got {other:?}"),
    }
}

/// Asserts a third-party credential rejected with 401 Unauthenticated and
/// `message`, without a session refresh: the client never resends a
/// credential call after a 401.
pub fn assert_credential_rejected(
    result: Result<(), Error>,
    message: &str,
    refreshed: &mut broadcast::Receiver<Session>,
) {
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, message);
    let refresh = refreshed.try_recv().map(|_| ());
    assert_eq!(
        refresh,
        Err(TryRecvError::Empty),
        "the session was refreshed"
    );
}

/// A device session and a socket connected with it over `protocol`.
pub async fn connected_socket(protocol: Protocol) -> (Client, Session, Socket) {
    let client = client();
    let session = device_session(&client).await;
    let socket = client.create_socket(SocketConfig {
        protocol,
        ..SocketConfig::default()
    });
    socket
        .connect(&session, false)
        .await
        .expect("socket connect failed");
    (client, session, socket)
}

/// The first event `pick` maps to `Some`, within 30 seconds (the matchmaker
/// runs every 15 seconds by default); other events are
/// skipped.
pub async fn next_event<T>(
    events: &mut broadcast::Receiver<RealtimeEvent>,
    mut pick: impl FnMut(RealtimeEvent) -> Option<T>,
) -> T {
    let wait = async {
        loop {
            let event = events.recv().await.expect("event channel closed");
            if let Some(found) = pick(event) {
                return found;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(30), wait)
        .await
        .expect("timed out waiting for a realtime event")
}

/// Waits `within` and panics if `pick` maps an event to `Some` before then;
/// other events are skipped.
pub async fn no_event<T>(
    events: &mut broadcast::Receiver<RealtimeEvent>,
    within: Duration,
    mut pick: impl FnMut(RealtimeEvent) -> Option<T>,
) {
    let wait = async {
        loop {
            let event = events.recv().await.expect("event channel closed");
            if pick(event).is_some() {
                return;
            }
        }
    };
    if tokio::time::timeout(within, wait).await.is_ok() {
        panic!("an unexpected realtime event arrived within {within:?}");
    }
}

/// How long a test waits to be sure an event does not arrive.
pub const QUIET: Duration = Duration::from_secs(2);

/// A user with a connected socket, subscribed to its events from the start.
pub struct Member {
    pub client: Client,
    pub session: Session,
    pub socket: Socket,
    pub events: broadcast::Receiver<RealtimeEvent>,
}

pub async fn member(protocol: Protocol) -> Member {
    let (client, session, socket) = connected_socket(protocol).await;
    let events = socket.events();
    Member {
        client,
        session,
        socket,
        events,
    }
}

/// The user ids in `presences`, in order.
pub fn user_ids(presences: &[UserPresence]) -> Vec<&str> {
    presences.iter().map(|p| p.user_id.as_str()).collect()
}
