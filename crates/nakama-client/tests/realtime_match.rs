//! Realtime match and matchmaker requests against a live Nakama server; run
//! with `cargo xtask itest`.

mod common;

use common::{connected_socket, next_event};
use nakama_client::realtime::matchmaker_matched;
use nakama_client::{Error, Protocol, RealtimeErrorCode, RealtimeEvent, Socket};
use std::collections::HashMap;

/// A joins a match, B joins it, B sends op 7 `[1, 2, 3]`, A receives it.
async fn exchange_match_data(protocol: Protocol) {
    let (_ca, _sa, a) = connected_socket(protocol).await;
    let (_cb, session_b, b) = connected_socket(protocol).await;
    let mut events_a = a.events();
    let created = a.create_match("").await.unwrap();

    let joined = b
        .join_match(&created.match_id, HashMap::new())
        .await
        .unwrap();

    assert_eq!(joined.match_id, created.match_id);
    // The server also reports the creator's own join to A, so wait for B's.
    let b_id = session_b.user_id();
    let presence = next_event(&mut events_a, |event| match event {
        RealtimeEvent::MatchPresence(p) if p.joins.iter().any(|j| j.user_id == b_id) => Some(p),
        _ => None,
    })
    .await;
    assert_eq!(presence.match_id, created.match_id);
    assert_eq!(presence.joins.len(), 1);
    assert_eq!(presence.joins[0].user_id, session_b.user_id());
    assert!(presence.leaves.is_empty());

    b.send_match_data(&created.match_id, 7, &[1, 2, 3], &[], true)
        .await
        .unwrap();

    let data = next_event(&mut events_a, |event| match event {
        RealtimeEvent::MatchData(d) => Some(d),
        _ => None,
    })
    .await;
    assert_eq!(data.match_id, created.match_id);
    assert_eq!(data.op_code, 7);
    assert_eq!(data.data, [1, 2, 3]);
    assert!(data.reliable, "sent as reliable");
    assert_eq!(data.presence.unwrap().user_id, session_b.user_id());
    b.leave_match(&created.match_id).await.unwrap();
    a.leave_match(&created.match_id).await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn create_match() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;

    let created = socket.create_match("").await.unwrap();

    assert!(!created.match_id.is_empty());
    assert!(!created.authoritative);
    assert_eq!(created.size, 1);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn two_players_exchange_match_data() {
    exchange_match_data(Protocol::Protobuf).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn json_protocol_round_trip() {
    exchange_match_data(Protocol::Json).await;
}

/// Adds `socket` to the matchmaker for two players and returns the matched
/// event's token once it arrives.
async fn matchmake(socket: &Socket, room: &str) -> String {
    let mut events = socket.events();
    let ticket = socket
        .add_matchmaker(
            2,
            2,
            &format!("+properties.room:{room}"),
            HashMap::from([("room".to_owned(), room.to_owned())]),
            HashMap::new(),
            None,
        )
        .await
        .unwrap();
    assert!(!ticket.ticket.is_empty());
    let matched = next_event(&mut events, |event| match event {
        RealtimeEvent::MatchmakerMatched(m) => Some(m),
        _ => None,
    })
    .await;
    assert_eq!(matched.ticket, ticket.ticket);
    assert_eq!(matched.users.len(), 2);
    match matched.id {
        Some(matchmaker_matched::Id::Token(token)) => token,
        other => panic!("expected a matchmaker token, got {other:?}"),
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn matchmaker_pairs_two_users_and_join_by_token() {
    let (_ca, _sa, a) = connected_socket(Protocol::Protobuf).await;
    let (_cb, _sb, b) = connected_socket(Protocol::Protobuf).await;

    // Unique, so no other ticket on the shared server can pair with these.
    let room = common::unique("room").replace('-', "");
    let (token_a, token_b) = tokio::join!(matchmake(&a, &room), matchmake(&b, &room));

    assert!(token_a == token_b, "matchmaker tokens differ");
    let (joined_a, joined_b) = tokio::join!(
        a.join_match_by_token(&token_a, HashMap::new()),
        b.join_match_by_token(&token_b, HashMap::new()),
    );
    let joined_a = joined_a.unwrap();
    let joined_b = joined_b.unwrap();
    assert_eq!(joined_a.match_id, joined_b.match_id);
    assert!(!joined_a.authoritative);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authoritative_match() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;
    let created = socket
        .rpc("clientrpc.create_authoritative_match", "{}", "")
        .await
        .unwrap();
    let id = serde_json::from_str::<serde_json::Value>(&created.payload).unwrap()["match_id"]
        .as_str()
        .unwrap()
        .to_owned();

    let joined = socket.join_match(&id, HashMap::new()).await.unwrap();

    assert!(joined.authoritative);
    assert_eq!(joined.match_id, id);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn join_unknown_match_is_match_not_found() {
    let (_client, _session, socket) = connected_socket(Protocol::Protobuf).await;

    let result = socket
        .join_match(
            "00000000-0000-0000-0000-000000000000.nakama1",
            HashMap::new(),
        )
        .await;

    match result {
        Err(Error::Realtime { code, .. }) => assert_eq!(code, RealtimeErrorCode::MatchNotFound),
        other => panic!("expected MatchNotFound, got {other:?}"),
    }
}
