//! Unit tests of the chat requests, against the fake socket transport.

use super::super::test_support::{Fixture, envelope, fixture, session};
use super::ChannelType;
use crate::realtime::{self, envelope::Message};
use crate::{Error, RealtimeErrorCode};
use pbjson_types::BoolValue;
use std::collections::HashMap;

const CHANNEL: &str = "2...lobby";
const CONTENT: &str = r#"{"msg":"hi"}"#;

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

fn ack() -> Option<Message> {
    Some(Message::ChannelMessageAck(realtime::ChannelMessageAck {
        channel_id: CHANNEL.into(),
        message_id: "m1".into(),
        ..Default::default()
    }))
}

fn sent_message(f: &Fixture) -> Option<Message> {
    f.fake.sent().remove(0).message
}

#[tokio::test]
async fn join_chat_sends_every_field_and_returns_channel() {
    let channel = realtime::Channel {
        id: CHANNEL.into(),
        room_name: "lobby".into(),
        ..Default::default()
    };
    let reply = channel.clone();
    let f = connected(move || Some(Message::Channel(reply.clone()))).await;
    let joined = f
        .socket
        .join_chat("lobby", ChannelType::Room, Some(false), Some(true))
        .await;
    assert_eq!(joined, Ok(channel));
    assert_eq!(
        sent_message(&f),
        Some(Message::ChannelJoin(realtime::ChannelJoin {
            target: "lobby".into(),
            r#type: 1,
            persistence: Some(BoolValue { value: false }),
            hidden: Some(BoolValue { value: true }),
        }))
    );
}

#[tokio::test]
async fn join_chat_maps_each_type_and_leaves_flags_unset() {
    let f = connected(|| Some(Message::Channel(Default::default()))).await;
    f.socket
        .join_chat("u1", ChannelType::DirectMessage, None, None)
        .await
        .unwrap();
    f.socket
        .join_chat("g1", ChannelType::Group, None, None)
        .await
        .unwrap();
    let joins: Vec<_> = f.fake.sent().into_iter().map(|e| e.message).collect();
    let join = |target: &str, r#type| {
        Some(Message::ChannelJoin(realtime::ChannelJoin {
            target: target.into(),
            r#type,
            persistence: None,
            hidden: None,
        }))
    };
    assert_eq!(joins, [join("u1", 2), join("g1", 3)]);
}

#[tokio::test]
async fn leave_chat_resolves_on_ack() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.leave_chat(CHANNEL).await, Ok(()));
    assert_eq!(
        sent_message(&f),
        Some(Message::ChannelLeave(realtime::ChannelLeave {
            channel_id: CHANNEL.into()
        }))
    );
}

#[tokio::test]
async fn write_chat_message_returns_ack() {
    let f = connected(ack).await;
    let written = f.socket.write_chat_message(CHANNEL, CONTENT).await.unwrap();
    assert_eq!(written.message_id, "m1");
    assert_eq!(
        sent_message(&f),
        Some(Message::ChannelMessageSend(realtime::ChannelMessageSend {
            channel_id: CHANNEL.into(),
            content: CONTENT.into(),
        }))
    );
}

#[tokio::test]
async fn update_chat_message_sends_ids_and_content() {
    let f = connected(ack).await;
    let updated = f.socket.update_chat_message(CHANNEL, "m1", CONTENT).await;
    assert_eq!(updated.unwrap().message_id, "m1");
    assert_eq!(
        sent_message(&f),
        Some(Message::ChannelMessageUpdate(
            realtime::ChannelMessageUpdate {
                channel_id: CHANNEL.into(),
                message_id: "m1".into(),
                content: CONTENT.into(),
            }
        ))
    );
}

#[tokio::test]
async fn remove_chat_message_sends_ids() {
    let f = connected(ack).await;
    let removed = f.socket.remove_chat_message(CHANNEL, "m1").await;
    assert_eq!(removed.unwrap().message_id, "m1");
    assert_eq!(
        sent_message(&f),
        Some(Message::ChannelMessageRemove(
            realtime::ChannelMessageRemove {
                channel_id: CHANNEL.into(),
                message_id: "m1".into(),
            }
        ))
    );
}

#[tokio::test]
async fn not_joined_is_bad_input() {
    let error = || {
        Some(Message::Error(realtime::Error {
            code: 3,
            message: "Must join channel before sending messages".into(),
            ..Default::default()
        }))
    };
    let f = connected(error).await;
    assert_eq!(
        f.socket.write_chat_message(CHANNEL, CONTENT).await,
        Err(Error::Realtime {
            code: RealtimeErrorCode::BadInput,
            message: "Must join channel before sending messages".into(),
            context: HashMap::new(),
        })
    );
}

#[tokio::test]
async fn unexpected_reply_names_no_payload() {
    let channel = || {
        Some(Message::Channel(realtime::Channel {
            id: "secret".into(),
            ..Default::default()
        }))
    };
    let f = connected(channel).await;
    let result = f.socket.write_chat_message(CHANNEL, CONTENT).await;
    let Err(Error::Decode(text)) = result else {
        panic!("not a decode error: {result:?}");
    };
    assert_eq!(text, "expected a ChannelMessageAck reply, got Channel");
    assert!(!text.contains("secret"));
}

#[tokio::test]
async fn error_then_ack_resolves_with_error_and_ignores_ack() {
    let mut f = fixture();
    f.fake.on_send(|sent| match sent.message {
        Some(Message::ChannelMessageUpdate(_)) => vec![
            envelope(
                &sent.cid,
                Message::Error(realtime::Error {
                    code: 0,
                    message: "Could not persist message update".into(),
                    ..Default::default()
                }),
            ),
            envelope(&sent.cid, Message::ChannelMessageAck(Default::default())),
        ],
        _ => vec![envelope(&sent.cid, Message::Pong(realtime::Pong {}))],
    });
    f.socket.connect(&session(), true).await.unwrap();
    let result = f.socket.update_chat_message(CHANNEL, "m1", CONTENT).await;
    assert!(
        matches!(
            result,
            Err(Error::Realtime {
                code: RealtimeErrorCode::RuntimeException,
                ..
            })
        ),
        "unexpected {result:?}"
    );
    assert_eq!(f.socket.ping().await, Ok(()));
    assert!(matches!(
        f.events.try_recv(),
        Ok(crate::RealtimeEvent::Connected)
    ));
    assert!(f.events.try_recv().is_err(), "the late ack became an event");
}
