//! Helpers for the integration tests that talk to a live Nakama server.

#![allow(dead_code)] // each test binary uses a different subset

use nakama_client::{AuthOptions, Client, ClientConfig, Error, Session};
use std::fmt::Debug;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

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

/// Asserts a rejected call: a 4xx API error, never a transport failure or 5xx.
pub fn assert_rejected<T: Debug>(result: Result<T, Error>) {
    assert_rejected_with(result, 400..500);
}

/// Asserts a rejected call whose HTTP status is in `statuses`.
pub fn assert_rejected_with<T: Debug>(result: Result<T, Error>, statuses: Range<u16>) {
    match result {
        Err(Error::Api { status, .. }) => {
            assert!(statuses.contains(&status), "status {status}");
        }
        other => panic!("expected an Error::Api in {statuses:?}, got {other:?}"),
    }
}
