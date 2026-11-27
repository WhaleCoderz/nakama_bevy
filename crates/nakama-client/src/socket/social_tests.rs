//! Unit tests of the RPC, status and notification messages, against the fake
//! socket transport.

use super::super::test_support::{Fixture, envelope, fixture, session};
use crate::realtime::{self, envelope::Message};
use crate::{Error, RealtimeErrorCode, RealtimeEvent, api};
use std::collections::HashMap;
use std::time::Duration;

/// A connected socket whose fake answers every request with `reply`.
async fn connected(reply: impl Fn() -> Option<Message> + Send + Sync + 'static) -> Fixture {
    let f = fixture();
    f.fake.on_send(move |sent| {
        vec![realtime::Envelope {
            cid: sent.cid.clone(),
            message: reply(),
        }]
    });
    f.socket.connect(&session(), true).await.unwrap();
    f
}

fn presence(user_id: &str) -> realtime::UserPresence {
    realtime::UserPresence {
        user_id: user_id.into(),
        session_id: format!("s-{user_id}"),
        username: user_id.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn rpc_sends_id_payload_and_http_key() {
    let reply = || {
        Some(Message::Rpc(api::Rpc {
            id: "echo".into(),
            payload: "{\"ok\":true}".into(),
            http_key: String::new(),
        }))
    };
    let f = connected(reply).await;
    let result = f.socket.rpc("echo", "{\"a\":1}", "key").await.unwrap();
    assert_eq!(result.payload, "{\"ok\":true}");
    f.socket.rpc("echo", "", "").await.unwrap();
    let sent = f.fake.sent();
    assert!(!sent[0].cid.is_empty());
    assert_eq!(
        sent[0].message,
        Some(Message::Rpc(api::Rpc {
            id: "echo".into(),
            payload: "{\"a\":1}".into(),
            http_key: "key".into(),
        }))
    );
    assert_eq!(
        sent[1].message,
        Some(Message::Rpc(api::Rpc {
            id: "echo".into(),
            ..Default::default()
        }))
    );
}

#[tokio::test]
async fn rpc_function_not_found_is_error_realtime() {
    let error = || {
        Some(Message::Error(realtime::Error {
            code: 6,
            message: "RPC function not found".into(),
            ..Default::default()
        }))
    };
    let f = connected(error).await;
    assert_eq!(
        f.socket.rpc("missing", "", "").await,
        Err(Error::Realtime {
            code: RealtimeErrorCode::RuntimeFunctionNotFound,
            message: "RPC function not found".into(),
            context: HashMap::new(),
        })
    );
}

#[tokio::test]
async fn rpc_with_a_non_rpc_reply_is_an_error() {
    let f = connected(|| None).await;
    let result = f.socket.rpc("echo", "", "").await;
    assert!(
        matches!(result, Err(Error::Decode(_))),
        "unexpected {result:?}"
    );
}

#[tokio::test]
async fn follow_users_sends_ids_and_usernames() {
    let status = realtime::Status {
        presences: vec![presence("u1")],
    };
    let reply = status.clone();
    let f = connected(move || Some(Message::Status(reply.clone()))).await;
    let result = f.socket.follow_users(&["u1", "u2"], &["bob"]).await;
    assert_eq!(result, Ok(status));
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::StatusFollow(realtime::StatusFollow {
            user_ids: vec!["u1".into(), "u2".into()],
            usernames: vec!["bob".into()],
        }))
    );
}

#[tokio::test]
async fn unfollow_users_resolves_on_ack() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.unfollow_users(&["u1"]).await, Ok(()));
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::StatusUnfollow(realtime::StatusUnfollow {
            user_ids: vec!["u1".into()],
        }))
    );
}

#[tokio::test]
async fn update_status_none_clears_status() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.update_status(None).await, Ok(()));
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::StatusUpdate(realtime::StatusUpdate {
            status: None
        }))
    );
}

#[tokio::test]
async fn update_status_some_sends_string_value() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.update_status(Some("in a match")).await, Ok(()));
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::StatusUpdate(realtime::StatusUpdate {
            status: Some(pbjson_types::StringValue {
                value: "in a match".into()
            }),
        }))
    );
}

#[tokio::test]
async fn requests_before_connect_are_not_connected() {
    let f = fixture();
    assert_eq!(f.socket.update_status(None).await, Err(Error::NotConnected));
    assert_eq!(f.socket.unfollow_users(&[]).await, Err(Error::NotConnected));
}

#[tokio::test]
async fn push_notifications_is_broadcast() {
    let mut f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let pushed = realtime::Notifications {
        notifications: vec![api::Notification {
            id: "n1".into(),
            subject: "hi".into(),
            ..Default::default()
        }],
    };
    f.fake
        .push(envelope("", Message::Notifications(pushed.clone())));
    let wait = async {
        loop {
            if let RealtimeEvent::Notifications(got) = f.events.recv().await.unwrap() {
                return got;
            }
        }
    };
    let got = tokio::time::timeout(Duration::from_secs(5), wait).await;
    assert_eq!(got.unwrap(), pushed);
}
