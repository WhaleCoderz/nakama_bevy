//! Realtime chat and channel history against a live Nakama server; run with
//! `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, connected_socket, next_event, no_event, unique};
use nakama_client::api::{ChannelMessage, ChannelMessageList};
use nakama_client::realtime::{Channel, UserPresence};
use nakama_client::{
    ChannelType, Client, Error, GrpcCode, Protocol, RealtimeErrorCode, RealtimeEvent, Session,
    Socket,
};
use std::time::Duration;
use tokio::sync::broadcast::Receiver;

/// The content of the first message in each test.
const HI: &str = r#"{"msg":"hi"}"#;

/// Nakama's `NotificationCodeDmRequest`.
const DM_REQUEST: i32 = -1;

/// How long a test waits to be sure an event does not arrive.
const QUIET: Duration = Duration::from_secs(2);

/// A user with a connected socket, subscribed to its events from the start.
struct Member {
    client: Client,
    session: Session,
    socket: Socket,
    events: Receiver<RealtimeEvent>,
}

async fn member(protocol: Protocol) -> Member {
    let (client, session, socket) = connected_socket(protocol).await;
    let events = socket.events();
    Member {
        client,
        session,
        socket,
        events,
    }
}

impl Member {
    /// Lists the history of `channel_id` as this user, with the server's
    /// default `forward` and no cursor.
    async fn history(
        &self,
        channel_id: &str,
        limit: Option<i32>,
    ) -> Result<ChannelMessageList, Error> {
        self.client
            .list_channel_messages(&self.session, channel_id, limit, None, None)
            .await
    }
}

/// Joins `room` with the server's defaults: persisted and visible.
async fn join_room(socket: &Socket, room: &str) -> Channel {
    socket
        .join_chat(room, ChannelType::Room, None, None)
        .await
        .expect("join_chat failed")
}

/// A and B over `protocol` in the new room `room`: A joins first, then B.
/// Returns them with B's join reply.
async fn two_in_room(protocol: Protocol, room: &str) -> (Member, Member, Channel) {
    let a = member(protocol).await;
    let b = member(protocol).await;
    join_room(&a.socket, room).await;
    let channel = join_room(&b.socket, room).await;
    (a, b, channel)
}

/// Writes `count` messages to `channel_id` in order and returns their ids.
async fn write_messages(socket: &Socket, channel_id: &str, count: usize) -> Vec<String> {
    let mut ids = Vec::with_capacity(count);
    for n in 0..count {
        let ack = socket.write_chat_message(channel_id, &format!(r#"{{"n":{n}}}"#));
        ids.push(ack.await.unwrap().message_id);
    }
    ids
}

/// The next `ChannelMessage` event with `code`: 0 new, 1 edit, 2 removal.
async fn next_message(events: &mut Receiver<RealtimeEvent>, code: i32) -> ChannelMessage {
    next_event(events, |event| match event {
        RealtimeEvent::ChannelMessage(m) if m.code.as_ref().map(|c| c.value) == Some(code) => {
            Some(m)
        }
        _ => None,
    })
    .await
}

/// The user ids in `presences`, in order.
fn user_ids(presences: &[UserPresence]) -> Vec<&str> {
    presences.iter().map(|p| p.user_id.as_str()).collect()
}

/// The message ids in `list`, in order.
fn message_ids(list: &ChannelMessageList) -> Vec<&str> {
    list.messages.iter().map(|m| &*m.message_id).collect()
}

/// A and B join one room and see each other; A's message reaches both.
async fn exchange_room_messages(protocol: Protocol) {
    let room = unique("room");
    let (mut a, mut b, channel) = two_in_room(protocol, &room).await;
    let (a_id, b_id) = (a.session.user_id(), b.session.user_id());

    let self_b = channel.self_.clone().expect("Channel.self_ is set");
    assert_eq!(self_b.user_id, b_id);
    assert_eq!(user_ids(&channel.presences), [a_id.as_str()]);
    assert_eq!(channel.id, format!("2...{room}"));
    assert_eq!(channel.room_name, room);
    let joined = next_event(&mut a.events, |event| match event {
        RealtimeEvent::ChannelPresence(p) if user_ids(&p.joins).contains(&b_id.as_str()) => Some(p),
        _ => None,
    })
    .await;
    assert_eq!(joined.channel_id, channel.id);
    assert_eq!(joined.room_name, room);
    assert_eq!(joined.joins, [self_b]);
    assert!(joined.leaves.is_empty());

    let ack = a.socket.write_chat_message(&channel.id, HI).await.unwrap();
    assert_eq!(ack.channel_id, channel.id);
    assert_eq!(ack.username, a.session.username());
    assert_eq!(ack.code.map(|c| c.value), Some(0));
    assert_eq!(ack.persistent.map(|p| p.value), Some(true));
    assert_eq!(ack.room_name, room);
    for events in [&mut a.events, &mut b.events] {
        let message = next_message(events, 0).await;
        assert_eq!(message.message_id, ack.message_id);
        assert_eq!(message.content, HI);
        assert_eq!(message.sender_id, a_id);
        assert_eq!(message.username, ack.username);
        assert_eq!(message.channel_id, channel.id);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn room_members_see_presence_and_messages() {
    exchange_room_messages(Protocol::Protobuf).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn json_chat_round_trip() {
    exchange_room_messages(Protocol::Json).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn edit_and_remove_arrive_with_codes() {
    let (a, mut b, channel) = two_in_room(Protocol::Protobuf, &unique("room")).await;
    let sent = a.socket.write_chat_message(&channel.id, HI).await.unwrap();
    next_message(&mut b.events, 0).await;
    let edit = r#"{"msg":"edited"}"#;

    let edited = a
        .socket
        .update_chat_message(&channel.id, &sent.message_id, edit)
        .await
        .unwrap();

    let update = next_message(&mut b.events, 1).await;
    assert_eq!(update.message_id, sent.message_id);
    assert_eq!(update.content, edit);
    assert_eq!(edited.code.map(|c| c.value), Some(1));

    let removed = a
        .socket
        .remove_chat_message(&channel.id, &sent.message_id)
        .await
        .unwrap();

    let removal = next_message(&mut b.events, 2).await;
    assert_eq!(removal.message_id, sent.message_id);
    assert_eq!(removal.content, "{}");
    assert_eq!(removed.code.map(|c| c.value), Some(2));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn leave_raises_presence_leave() {
    let (mut a, b, channel) = two_in_room(Protocol::Protobuf, &unique("room")).await;
    let b_id = b.session.user_id();

    b.socket.leave_chat(&channel.id).await.unwrap();

    let left = next_event(&mut a.events, |event| match event {
        RealtimeEvent::ChannelPresence(p) if p.leaves.iter().any(|l| l.user_id == b_id) => Some(p),
        _ => None,
    })
    .await;
    assert_eq!(left.channel_id, channel.id);
    assert_eq!(user_ids(&left.leaves), [b_id.as_str()]);
    assert!(left.joins.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn hidden_join_raises_no_presence() {
    let room = unique("room");
    let mut a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let a_id = a.session.user_id();
    join_room(&a.socket, &room).await;
    // The server reports a joiner's own join to it; drain A's first.
    next_event(&mut a.events, |event| match event {
        RealtimeEvent::ChannelPresence(p) if user_ids(&p.joins) == [a_id.as_str()] => Some(p),
        _ => None,
    })
    .await;

    let channel = b
        .socket
        .join_chat(&room, ChannelType::Room, None, Some(true))
        .await
        .unwrap();

    assert_eq!(user_ids(&channel.presences), [a_id.as_str()]);
    no_event(&mut a.events, QUIET, |event| match event {
        RealtimeEvent::ChannelPresence(p) => Some(p),
        _ => None,
    })
    .await;
    a.socket.write_chat_message(&channel.id, HI).await.unwrap();
    let message = next_message(&mut b.events, 0).await;
    assert_eq!(message.content, HI);
    assert_eq!(message.sender_id, a_id);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unpersisted_message_is_missing_from_history() {
    let mut a = member(Protocol::Protobuf).await;
    let channel = a
        .socket
        .join_chat(&unique("room"), ChannelType::Room, Some(false), None)
        .await
        .unwrap();
    assert_eq!(channel.self_.as_ref().map(|p| p.persistence), Some(false));

    let ack = a.socket.write_chat_message(&channel.id, HI).await.unwrap();

    assert_eq!(ack.persistent.map(|p| p.value), Some(false));
    let delivered = next_message(&mut a.events, 0).await;
    assert_eq!(delivered.message_id, ack.message_id);
    assert_eq!(delivered.persistent.map(|p| p.value), Some(false));
    // The room is new, so the history holds no message at all.
    let history = a.history(&channel.id, Some(100)).await.unwrap();
    assert!(history.messages.is_empty(), "got {history:?}");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn history_lists_in_both_directions_and_pages() {
    let a = member(Protocol::Protobuf).await;
    let channel = join_room(&a.socket, &unique("room")).await;
    let ids = write_messages(&a.socket, &channel.id, 3).await;
    let list = |forward: bool, limit: i32, cursor: Option<&str>| {
        a.client
            .list_channel_messages(&a.session, &channel.id, Some(limit), Some(forward), cursor)
    };

    let first = list(true, 2, None).await.unwrap();
    assert_eq!(message_ids(&first), [ids[0].as_str(), ids[1].as_str()]);
    assert!(!first.next_cursor.is_empty(), "no next cursor");

    let second = list(true, 2, Some(&first.next_cursor)).await.unwrap();
    assert_eq!(message_ids(&second), [ids[2].as_str()]);
    assert_eq!(second.next_cursor, "");

    let newest = list(false, 3, None).await.unwrap();
    let expected = [ids[2].as_str(), ids[1].as_str(), ids[0].as_str()];
    assert_eq!(message_ids(&newest), expected);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn history_default_limit_is_one() {
    let a = member(Protocol::Protobuf).await;
    let channel = join_room(&a.socket, &unique("room")).await;
    let ids = write_messages(&a.socket, &channel.id, 2).await;

    let history = a.history(&channel.id, None).await.unwrap();

    // One message, the oldest: `forward` defaults to true.
    assert_eq!(history.messages.len(), 1);
    assert_eq!(message_ids(&history), [ids[0].as_str()]);
    assert!(!history.next_cursor.is_empty(), "no next cursor");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn history_of_room_with_space_and_non_ascii() {
    let a = member(Protocol::Protobuf).await;
    let room = format!("café lounge {}", unique("room"));
    let channel = join_room(&a.socket, &room).await;
    assert_eq!(channel.room_name, room);

    let ack = a.socket.write_chat_message(&channel.id, HI).await.unwrap();

    let history = a.history(&channel.id, Some(100)).await.unwrap();
    assert_eq!(message_ids(&history), [ack.message_id.as_str()]);
    assert_eq!(history.messages[0].room_name, room);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn history_error_cases() {
    let a = member(Protocol::Protobuf).await;
    // The message shows the empty id reached the handler, not a 404.
    let message = "Invalid channel ID.";

    for channel_id in ["", "not-a-channel"] {
        let result = a.history(channel_id, None).await;

        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    }
    // A room named with `/` joins and chats, but Nakama 3.42 routes the
    // decoded path, so the `%2F` in its id splits the route: 404.
    let channel = join_room(&a.socket, &format!("a/b {}", unique("room"))).await;
    a.socket.write_chat_message(&channel.id, HI).await.unwrap();
    let result = a.history(&channel.id, None).await;
    assert_api_error_message(result, 404, GrpcCode::NotFound, "Not Found");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn direct_message_join_notifies_the_other_user() {
    let a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let (a_id, b_id) = (a.session.user_id(), b.session.user_id());

    let channel = a
        .socket
        .join_chat(&b_id, ChannelType::DirectMessage, None, None)
        .await
        .unwrap();

    // The server orders the pair of user ids as strings.
    let mut pair = [a_id.as_str(), b_id.as_str()];
    pair.sort_unstable();
    assert_eq!([&*channel.user_id_one, &*channel.user_id_two], pair);
    assert_eq!(channel.id, format!("4.{}.{}.", pair[0], pair[1]));
    let pushed = next_event(&mut b.events, |event| match event {
        RealtimeEvent::Notifications(n) => Some(n),
        _ => None,
    })
    .await;
    assert_eq!(pushed.notifications.len(), 1);
    let notification = &pushed.notifications[0];
    let username = a.session.username();
    assert_eq!(notification.code, DM_REQUEST);
    assert_eq!(notification.subject, format!("{username} wants to chat"));
    let content = format!(r#"{{"username":"{username}"}}"#);
    assert_eq!(notification.content, content);
    assert_eq!(notification.sender_id, a_id);
    assert!(notification.persistent);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn group_chat_join() {
    let a = member(Protocol::Protobuf).await;
    let payload = format!(r#"{{"name":"{}"}}"#, unique("group"));
    let created = a
        .socket
        .rpc("clientrpc.create_group", &payload, "")
        .await
        .unwrap();
    let reply: serde_json::Value = serde_json::from_str(&created.payload).unwrap();
    let group_id = reply["group_id"].as_str().expect("a group_id string");

    let channel = a
        .socket
        .join_chat(group_id, ChannelType::Group, None, None)
        .await
        .unwrap();

    assert_eq!(channel.group_id, group_id);
    assert_eq!(channel.id, format!("3.{group_id}.."));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn write_without_join_is_bad_input() {
    let a = member(Protocol::Protobuf).await;

    let result = a.socket.write_chat_message("2...nowhere", HI).await;

    match result {
        Err(Error::Realtime { code, message, .. }) => {
            assert_eq!(code, RealtimeErrorCode::BadInput);
            assert_eq!(message, "Must join channel before sending messages");
        }
        other => panic!("expected BadInput, got {other:?}"),
    }
}
