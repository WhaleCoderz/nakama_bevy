//! Unit tests of the match and matchmaker requests, against the fake socket
//! transport.

use super::super::test_support::{Fixture, envelope, fixture, session};
use crate::realtime::{self, envelope::Message, match_join};
use crate::{Error, RealtimeErrorCode};
use std::collections::HashMap;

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

fn metadata() -> HashMap<String, String> {
    [("mode".to_string(), "ranked".to_string())].into()
}

fn the_match(match_id: &str) -> realtime::Match {
    realtime::Match {
        match_id: match_id.into(),
        authoritative: true,
        size: 2,
        ..Default::default()
    }
}

#[tokio::test]
async fn create_match_sends_name_and_returns_match() {
    let f = connected(|| Some(Message::Match(the_match("m1")))).await;
    let created = f.socket.create_match("arena").await.unwrap();
    assert_eq!(created, the_match("m1"));
    let sent = f.fake.sent();
    assert_eq!(sent.len(), 1);
    assert!(!sent[0].cid.is_empty());
    assert_eq!(
        sent[0].message,
        Some(Message::MatchCreate(realtime::MatchCreate {
            name: "arena".into()
        }))
    );
}

#[tokio::test]
async fn create_match_without_a_name_sends_an_empty_name() {
    let f = connected(|| Some(Message::Match(the_match("m1")))).await;
    f.socket.create_match("").await.unwrap();
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::MatchCreate(realtime::MatchCreate::default()))
    );
}

#[tokio::test]
async fn join_match_by_id_and_by_token_use_the_oneof() {
    let f = connected(|| Some(Message::Match(the_match("m1")))).await;
    assert_eq!(
        f.socket.join_match("m1", metadata()).await.unwrap(),
        the_match("m1")
    );
    f.socket.join_match_by_token("t", metadata()).await.unwrap();
    let joins: Vec<_> = f.fake.sent().into_iter().map(|e| e.message).collect();
    assert_eq!(
        joins,
        [
            Some(Message::MatchJoin(realtime::MatchJoin {
                id: Some(match_join::Id::MatchId("m1".into())),
                metadata: metadata(),
            })),
            Some(Message::MatchJoin(realtime::MatchJoin {
                id: Some(match_join::Id::Token("t".into())),
                metadata: metadata(),
            })),
        ]
    );
}

#[tokio::test]
async fn join_match_with_a_non_match_reply_is_an_error() {
    let f = connected(|| None).await;
    let result = f.socket.join_match("m1", HashMap::new()).await;
    assert!(
        matches!(result, Err(Error::Decode(_))),
        "unexpected {result:?}"
    );
}

#[tokio::test]
async fn leave_match_resolves_on_ack() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.leave_match("m1").await, Ok(()));
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::MatchLeave(realtime::MatchLeave {
            match_id: "m1".into()
        }))
    );
}

#[tokio::test]
async fn send_match_data_sends_every_field_without_cid() {
    let f = connected(|| None).await;
    let to = [presence("u1"), presence("u2")];
    let sent = f.socket.send_match_data("m1", 7, b"\x01\x02", &to, true);
    assert_eq!(sent.await, Ok(()));
    assert_eq!(
        f.fake.sent(),
        [envelope(
            "",
            Message::MatchDataSend(realtime::MatchDataSend {
                match_id: "m1".into(),
                op_code: 7,
                data: vec![1, 2],
                presences: to.to_vec(),
                reliable: true,
            })
        )]
    );
}

#[tokio::test]
async fn add_matchmaker_sends_every_field() {
    let ticket = || {
        Some(Message::MatchmakerTicket(realtime::MatchmakerTicket {
            ticket: "tk".into(),
        }))
    };
    let f = connected(ticket).await;
    let strings: HashMap<String, String> = [("region".to_string(), "eu".to_string())].into();
    let numbers: HashMap<String, f64> = [("skill".to_string(), 12.5)].into();
    let result = f
        .socket
        .add_matchmaker(
            2,
            4,
            "+properties.region:eu",
            strings.clone(),
            numbers.clone(),
            Some(2),
        )
        .await;
    assert_eq!(result.unwrap().ticket, "tk");
    f.socket
        .add_matchmaker(2, 4, "*", HashMap::new(), HashMap::new(), None)
        .await
        .unwrap();
    let sent = f.fake.sent();
    assert_eq!(
        sent[0].message,
        Some(Message::MatchmakerAdd(realtime::MatchmakerAdd {
            min_count: 2,
            max_count: 4,
            query: "+properties.region:eu".into(),
            string_properties: strings,
            numeric_properties: numbers,
            count_multiple: Some(pbjson_types::Int32Value { value: 2 }),
        }))
    );
    let Some(Message::MatchmakerAdd(second)) = &sent[1].message else {
        panic!("not a MatchmakerAdd: {:?}", sent[1]);
    };
    assert_eq!(second.count_multiple, None);
}

#[tokio::test]
async fn remove_matchmaker_resolves_on_ack() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.remove_matchmaker("tk").await, Ok(()));
    assert_eq!(
        f.fake.sent()[0].message,
        Some(Message::MatchmakerRemove(realtime::MatchmakerRemove {
            ticket: "tk".into()
        }))
    );
}

#[tokio::test]
async fn match_not_found_is_error_realtime() {
    let error = || {
        Some(Message::Error(realtime::Error {
            code: 4,
            message: "match not found".into(),
            ..Default::default()
        }))
    };
    let f = connected(error).await;
    assert_eq!(
        f.socket.join_match("gone", HashMap::new()).await,
        Err(Error::Realtime {
            code: RealtimeErrorCode::MatchNotFound,
            message: "match not found".into(),
            context: HashMap::new(),
        })
    );
}

#[tokio::test]
async fn requests_before_connect_are_not_connected() {
    let f = fixture();
    assert_eq!(f.socket.leave_match("m1").await, Err(Error::NotConnected));
    let sent = f.socket.send_match_data("m1", 1, b"", &[], false);
    assert_eq!(sent.await, Err(Error::NotConnected));
}
