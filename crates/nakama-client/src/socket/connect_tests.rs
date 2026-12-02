//! Unit tests of the one refresh and retry after a 401 on connect.

use super::test_support::{fixture, session};
use super::url::socket_url;
use super::*;
use crate::client::fixtures::{
    FAR_FUTURE, REFRESH_PATH, header, path, paths, refresh_response, session_expiring_in,
};
use crate::testing::{FakeHttpTransport, FakeSocketTransport, fake_jwt, json_response};
use crate::transport::upgrade_rejection;
use crate::{Client, ClientConfig, Error, Session};
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

fn refreshes(paths: &[String]) -> usize {
    paths.iter().filter(|p| *p == REFRESH_PATH).count()
}

#[tokio::test]
async fn connect_refreshes_and_retries_once_after_401() {
    let f = fixture();
    let session = session();
    let before = session.token();
    let mut refreshed = f.client.session_refreshed();
    f.fake.fail_next_connect(upgrade_rejection(401));

    assert_eq!(f.socket.connect(&session, true).await, Ok(()));

    let connects = f.fake.connects();
    assert_eq!(connects.len(), 2);
    assert_ne!(connects[0].url, connects[1].url);
    assert_ne!(session.token(), before);
    assert_eq!(connects[1].url, url_for(&session));
    assert_eq!(refreshes(&paths(&f.http)), 1);
    assert!(refreshed.try_recv().is_ok());
    assert!(refreshed.try_recv().is_err());
    assert!(f.socket.is_connected());
}

fn url_for(session: &Session) -> String {
    socket_url(
        &ClientConfig::default(),
        &session.token(),
        true,
        Protocol::Protobuf,
    )
}

#[tokio::test]
async fn connect_401_twice_returns_the_error() {
    let f = fixture();
    f.fake.fail_next_connect(upgrade_rejection(401));
    f.fake.fail_next_connect(upgrade_rejection(401));

    let result = f.socket.connect(&session(), true).await;

    assert!(
        matches!(result, Err(Error::Api { status: 401, .. })),
        "{result:?}"
    );
    assert_eq!(f.fake.connects().len(), 2);
    assert_eq!(refreshes(&paths(&f.http)), 1);
    assert!(!f.socket.is_connected());
}

#[tokio::test]
async fn connect_401_with_auto_refresh_off_is_not_retried() {
    let f = fixture();
    let config = ClientConfig {
        auto_refresh: false,
        ..ClientConfig::default()
    };
    let client = Client::with_transport(config, f.http.clone());
    let socket = client.create_socket_with_transport(SocketConfig::default(), f.fake.clone());
    f.fake.fail_next_connect(upgrade_rejection(401));

    let result = socket.connect(&session(), true).await;

    assert!(
        matches!(result, Err(Error::Api { status: 401, .. })),
        "{result:?}"
    );
    assert_eq!(f.fake.connects().len(), 1);
    assert!(f.http.requests().is_empty());
}

#[tokio::test]
async fn connect_401_without_a_refresh_token_is_not_retried() {
    let f = fixture();
    let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
    let session = Session::restore(&token, "").unwrap();
    f.fake.fail_next_connect(upgrade_rejection(401));

    let result = f.socket.connect(&session, true).await;

    assert!(
        matches!(result, Err(Error::Api { status: 401, .. })),
        "{result:?}"
    );
    assert_eq!(f.fake.connects().len(), 1);
    assert!(f.http.requests().is_empty());
}

/// Review Focus 3: a socket connect and a bearer call that both hold the same
/// stale token both get a 401, and single-flight (`refresh_if_token_unchanged`)
/// makes them refresh once between them. The HTTP fake's delay keeps the
/// bearer call's request in flight while the socket refreshes, so both really
/// send the stale token.
#[tokio::test]
async fn connect_and_bearer_call_401_on_the_same_token_refresh_once() {
    let session = session_expiring_in(3600, FAR_FUTURE);
    let stale = session.token();
    let stale_header = format!("Bearer {stale}");
    let refresh_count = Arc::new(AtomicUsize::new(0));
    let stale_401s = Arc::new(AtomicUsize::new(0));
    let (refreshes, rejected) = (Arc::clone(&refresh_count), Arc::clone(&stale_401s));
    let http = FakeHttpTransport::new(move |request| {
        if path(request) == REFRESH_PATH {
            refreshes.fetch_add(1, Ordering::SeqCst);
            return json_response(200, refresh_response());
        }
        if header(request, "Authorization") == Some(stale_header.as_str()) {
            rejected.fetch_add(1, Ordering::SeqCst);
            return json_response(401, json!({"code": 16, "message": "stale"}));
        }
        json_response(200, json!({"user": {"id": "user-1"}}))
    })
    .with_delay(Duration::from_millis(50));
    let client = Client::with_transport(ClientConfig::default(), http.clone());
    let fake = FakeSocketTransport::new(Protocol::Protobuf);
    let socket = client.create_socket_with_transport(SocketConfig::default(), fake.clone());
    fake.fail_next_connect(upgrade_rejection(401));

    let (connected, account) =
        tokio::join!(socket.connect(&session, true), client.get_account(&session));

    assert_eq!(connected, Ok(()));
    assert_eq!(account.unwrap().user.unwrap().id, "user-1");
    let connects = fake.connects();
    assert_eq!(connects.len(), 2);
    assert!(
        connects[0].url.contains(&stale),
        "first connect used the stale token"
    );
    assert!(
        !connects[1].url.contains(&stale),
        "retry used the stale token"
    );
    assert_eq!(
        stale_401s.load(Ordering::SeqCst),
        1,
        "bearer call sent the stale token"
    );
    assert_eq!(refresh_count.load(Ordering::SeqCst), 1);
}
