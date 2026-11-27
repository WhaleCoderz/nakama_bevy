//! Realtime RPC, status and notification requests against a live Nakama
//! server; run with `cargo xtask itest`.

mod common;

use common::{connected_socket, next_event};
use nakama_client::{Error, Protocol, RealtimeErrorCode, RealtimeEvent};

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rpc_echo() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;

    let reply = socket
        .rpc("clientrpc.rpc", r#"{"hello":"world"}"#, "")
        .await
        .unwrap();

    assert_eq!(reply.id, "clientrpc.rpc");
    assert_eq!(reply.payload, r#"{"hello":"world"}"#);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rpc_error_is_runtime_function_exception() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;

    let result = socket.rpc("clientrpc.rpc_error", "", "").await;

    match result {
        Err(Error::Realtime { code, message, .. }) => {
            assert_eq!(code, RealtimeErrorCode::RuntimeFunctionException);
            assert_eq!(message, "rpc_error: intentional error for testing");
        }
        other => panic!("expected a realtime error, got {other:?}"),
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn notification_push() {
    let (_ca, _sa, _a) = connected_socket(Protocol::Protobuf).await;
    let (_cb, session_b, b) = connected_socket(Protocol::Protobuf).await;
    let (_cs, _ss, sender) = connected_socket(Protocol::Protobuf).await;
    let mut events = b.events();
    let payload = format!(r#"{{"user_id":"{}"}}"#, session_b.user_id());

    sender
        .rpc("clientrpc.send_notification", &payload, "")
        .await
        .unwrap();

    let pushed = next_event(&mut events, |event| match event {
        RealtimeEvent::Notifications(n) => Some(n),
        _ => None,
    })
    .await;
    assert_eq!(pushed.notifications.len(), 1);
    let notification = &pushed.notifications[0];
    assert_eq!(notification.subject, "Test Notification");
    assert_eq!(notification.code, 1);
    assert_eq!(notification.content, r#"{"message":"test notification"}"#);
    assert!(notification.persistent);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn status_follow_update_unfollow() {
    let (_ca, _sa, a) = connected_socket(Protocol::Protobuf).await;
    let (_cb, session_b, b) = connected_socket(Protocol::Protobuf).await;
    let mut events = a.events();
    b.update_status(Some("online")).await.unwrap();

    let followed = a.follow_users(&[&session_b.user_id()], &[]).await.unwrap();
    assert_eq!(followed.presences.len(), 1);
    assert_eq!(followed.presences[0].user_id, session_b.user_id());

    b.update_status(Some("busy")).await.unwrap();

    let presence = next_event(&mut events, |event| match event {
        RealtimeEvent::StatusPresence(p) => p
            .joins
            .into_iter()
            .find(|join| join.status.as_ref().is_some_and(|s| s.value == "busy")),
        _ => None,
    })
    .await;
    assert_eq!(presence.user_id, session_b.user_id());
    a.unfollow_users(&[&session_b.user_id()]).await.unwrap();
}
