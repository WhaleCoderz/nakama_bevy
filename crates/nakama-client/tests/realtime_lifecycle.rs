//! Realtime socket lifecycle against a live Nakama server; run with
//! `cargo xtask itest`.

mod common;

use common::{client, connected_socket, device_session, next_event};
use nakama_client::testing::fake_jwt;
use nakama_client::{
    ClientConfig, DisconnectInfo, Error, Protocol, RealtimeEvent, Session, SocketConfig,
};
use std::time::Duration;

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn reconnect_after_disconnect() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;

    socket.disconnect().await.unwrap();
    assert!(!socket.is_connected());
    socket.reconnect().await.unwrap();

    assert!(socket.is_connected());
    socket.ping().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn server_side_disconnect() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;
    let mut events = socket.events();

    // The server closes the connection while it answers, so the reply may or
    // may not arrive before the close; only the event is pinned.
    let _ = socket.rpc("clientrpc.session_disconnect", "", "").await;

    let info = next_event(&mut events, |event| match event {
        RealtimeEvent::Disconnected(info) => Some(info),
        _ => None,
    })
    .await;
    // Nakama 3.42 always closes with 1000 and puts the cause in the reason.
    let expected = DisconnectInfo {
        code: 1000,
        reason: "server-side session disconnect".into(),
        remote: true,
    };
    assert_eq!(info, expected);
    assert!(!socket.is_connected());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn double_connect_is_already_connected() {
    let (_client, session, socket) = connected_socket(Protocol::Protobuf).await;

    let result = socket.connect(&session, false).await;

    assert!(matches!(result, Err(Error::AlreadyConnected)), "{result:?}");
    socket.ping().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rapid_connect_disconnect() {
    let client = client();
    let session = device_session(&client).await;
    let socket = client.create_socket(SocketConfig::default());

    for _ in 0..10 {
        socket.connect(&session, false).await.unwrap();
        socket.disconnect().await.unwrap();
    }

    assert!(!socket.is_connected());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn connect_with_bad_token_is_401() {
    let client = client();
    let far_future = 4_000_000_000;
    let token = fake_jwt("user-id", "name", far_future, &[]);
    let session = Session::restore(&token, "").unwrap();
    let socket = client.create_socket(SocketConfig::default());

    let result = socket.connect(&session, false).await;

    assert!(
        matches!(result, Err(Error::Api { status: 401, .. })),
        "{result:?}"
    );
    assert!(!socket.is_connected());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn connect_with_a_rejected_token_refreshes_and_connects() {
    let client = client();
    let session = device_session(&client).await;
    let rejected = fake_jwt(&session.user_id(), &session.username(), 4_000_000_000, &[]);
    let stale = Session::restore(&rejected, &session.refresh_token()).unwrap();
    let socket = client.create_socket(SocketConfig::default());

    socket.connect(&stale, false).await.unwrap();

    assert_ne!(stale.token(), rejected);
    socket.ping().await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn connect_refreshes_first() {
    let defaults = client();
    let session = device_session(&defaults).await;
    let before = session.token();
    let client = nakama_client::Client::new(ClientConfig {
        auto_refresh_threshold: Duration::from_secs(24 * 60 * 60),
        host: std::env::var("NAKAMA_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned()),
        server_key: "defaultkey".to_owned(),
        ..ClientConfig::default()
    })
    .unwrap();
    let socket = client.create_socket(SocketConfig::default());
    // The refresh re-signs within the same second with the same claims, so a
    // changed token needs a new second.
    tokio::time::sleep(Duration::from_millis(1100)).await;

    socket.connect(&session, false).await.unwrap();

    assert_ne!(session.token(), before);
    socket.ping().await.unwrap();
}
