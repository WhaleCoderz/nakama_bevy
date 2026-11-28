//! Unit tests of the party member, join request and matchmaker requests,
//! against the fake socket transport.

use super::super::test_support::{Fixture, fixture, session};
use crate::realtime::{self, envelope::Message};
use crate::{Error, RealtimeErrorCode, RealtimeEvent};
use pbjson_types::Int32Value;
use std::collections::HashMap;
use std::time::Duration;

const PARTY: &str = "p1.nakama";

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

fn join_request() -> realtime::PartyJoinRequest {
    realtime::PartyJoinRequest {
        party_id: PARTY.into(),
        presences: vec![presence("u2")],
    }
}

fn ticket() -> realtime::PartyMatchmakerTicket {
    realtime::PartyMatchmakerTicket {
        party_id: PARTY.into(),
        ticket: "t1".into(),
    }
}

/// Waits for the first event `pick` accepts.
async fn next_event<T>(f: &mut Fixture, pick: impl Fn(RealtimeEvent) -> Option<T>) -> T {
    let wait = async {
        loop {
            if let Some(got) = pick(f.events.recv().await.unwrap()) {
                return got;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(5), wait)
        .await
        .expect("no matching event")
}

#[tokio::test]
async fn promote_accept_and_remove_send_the_full_presence() {
    let f = connected(|| None).await;
    let who = presence("u2");
    assert_eq!(f.socket.promote_party_member(PARTY, &who).await, Ok(()));
    assert_eq!(f.socket.accept_party_member(PARTY, &who).await, Ok(()));
    assert_eq!(f.socket.remove_party_member(PARTY, &who).await, Ok(()));
    let id = || PARTY.to_owned();
    let sent: Vec<_> = f.fake.sent().into_iter().map(|e| e.message).collect();
    assert_eq!(
        sent,
        [
            Some(Message::PartyPromote(realtime::PartyPromote {
                party_id: id(),
                presence: Some(presence("u2")),
            })),
            Some(Message::PartyAccept(realtime::PartyAccept {
                party_id: id(),
                presence: Some(presence("u2")),
            })),
            Some(Message::PartyRemove(realtime::PartyRemove {
                party_id: id(),
                presence: Some(presence("u2")),
            })),
        ]
    );
}

#[tokio::test]
async fn list_party_join_requests_returns_the_reply() {
    let reply = join_request();
    let f = connected(move || Some(Message::PartyJoinRequest(reply.clone()))).await;
    assert_eq!(
        f.socket.list_party_join_requests(PARTY).await,
        Ok(join_request())
    );
    assert_eq!(
        f.fake.sent().remove(0).message,
        Some(Message::PartyJoinRequestList(
            realtime::PartyJoinRequestList {
                party_id: PARTY.into(),
            }
        ))
    );
}

#[tokio::test]
async fn add_matchmaker_party_sends_every_field() {
    let reply = ticket();
    let f = connected(move || Some(Message::PartyMatchmakerTicket(reply.clone()))).await;
    let strings: HashMap<String, String> = [("region".to_string(), "eu".to_string())].into();
    let numbers: HashMap<String, f64> = [("skill".to_string(), 7.5)].into();
    let got = f
        .socket
        .add_matchmaker_party(PARTY, 2, 4, "*", strings.clone(), numbers.clone(), Some(2))
        .await;
    assert_eq!(got, Ok(ticket()));
    let none = f
        .socket
        .add_matchmaker_party(PARTY, 2, 4, "*", HashMap::new(), HashMap::new(), None)
        .await;
    assert_eq!(none, Ok(ticket()));
    let sent: Vec<_> = f.fake.sent().into_iter().map(|e| e.message).collect();
    assert_eq!(
        sent,
        [
            Some(Message::PartyMatchmakerAdd(realtime::PartyMatchmakerAdd {
                party_id: PARTY.into(),
                min_count: 2,
                max_count: 4,
                query: "*".into(),
                string_properties: strings,
                numeric_properties: numbers,
                count_multiple: Some(Int32Value { value: 2 }),
            })),
            Some(Message::PartyMatchmakerAdd(realtime::PartyMatchmakerAdd {
                party_id: PARTY.into(),
                min_count: 2,
                max_count: 4,
                query: "*".into(),
                count_multiple: None,
                ..Default::default()
            })),
        ]
    );
}

#[tokio::test]
async fn remove_matchmaker_party_sends_the_ticket() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.remove_matchmaker_party(PARTY, "t1").await, Ok(()));
    assert_eq!(
        f.fake.sent().remove(0).message,
        Some(Message::PartyMatchmakerRemove(
            realtime::PartyMatchmakerRemove {
                party_id: PARTY.into(),
                ticket: "t1".into(),
            }
        ))
    );
}

#[tokio::test]
async fn leader_only_is_bad_input() {
    let text = "Error promoting new party leader: party leader only";
    let f = connected(move || {
        Some(Message::Error(realtime::Error {
            code: 3,
            message: text.into(),
            ..Default::default()
        }))
    })
    .await;
    assert_eq!(
        f.socket.promote_party_member(PARTY, &presence("u2")).await,
        Err(Error::Realtime {
            code: RealtimeErrorCode::BadInput,
            message: text.into(),
            context: HashMap::new(),
        })
    );
}

#[tokio::test]
async fn join_request_reply_and_push_split_by_cid() {
    let reply = join_request();
    let mut f = connected(move || Some(Message::PartyJoinRequest(reply.clone()))).await;
    f.socket.list_party_join_requests(PARTY).await.unwrap();
    assert!(
        matches!(f.events.try_recv(), Ok(RealtimeEvent::Connected)),
        "expected Connected first"
    );
    assert!(f.events.try_recv().is_err(), "the reply raised an event");

    let pushed = realtime::PartyJoinRequest {
        party_id: "p2.nakama".into(),
        presences: vec![presence("u3")],
    };
    f.fake.push(realtime::Envelope {
        cid: String::new(),
        message: Some(Message::PartyJoinRequest(pushed.clone())),
    });
    let got = next_event(&mut f, |event| match event {
        RealtimeEvent::PartyJoinRequest(request) => Some(request),
        _ => None,
    })
    .await;
    assert_eq!(got, pushed);
}

#[tokio::test]
async fn matchmaker_ticket_reply_and_push_split_by_cid() {
    let reply = ticket();
    let mut f = connected(move || Some(Message::PartyMatchmakerTicket(reply.clone()))).await;
    f.socket
        .add_matchmaker_party(PARTY, 2, 4, "*", HashMap::new(), HashMap::new(), None)
        .await
        .unwrap();
    assert!(
        matches!(f.events.try_recv(), Ok(RealtimeEvent::Connected)),
        "expected Connected first"
    );
    assert!(f.events.try_recv().is_err(), "the reply raised an event");

    let pushed = realtime::PartyMatchmakerTicket {
        party_id: PARTY.into(),
        ticket: "t2".into(),
    };
    f.fake.push(realtime::Envelope {
        cid: String::new(),
        message: Some(Message::PartyMatchmakerTicket(pushed.clone())),
    });
    let got = next_event(&mut f, |event| match event {
        RealtimeEvent::PartyMatchmakerTicket(ticket) => Some(ticket),
        _ => None,
    })
    .await;
    assert_eq!(got, pushed);
}

#[tokio::test]
async fn party_leader_push_is_an_event() {
    let mut f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let leader = realtime::PartyLeader {
        party_id: PARTY.into(),
        presence: Some(presence("u2")),
    };
    f.fake.push(realtime::Envelope {
        cid: String::new(),
        message: Some(Message::PartyLeader(leader.clone())),
    });
    let got = next_event(&mut f, |event| match event {
        RealtimeEvent::PartyLeader(leader) => Some(leader),
        _ => None,
    })
    .await;
    assert_eq!(got, leader);
}

#[tokio::test]
async fn unexpected_reply_names_no_payload() {
    let wrong = || {
        Some(Message::Party(realtime::Party {
            label: "secret".into(),
            ..Default::default()
        }))
    };
    let f = connected(wrong).await;
    let result = f.socket.list_party_join_requests(PARTY).await;
    let Err(Error::Decode(text)) = result else {
        panic!("not a decode error: {result:?}");
    };
    assert_eq!(text, "expected a PartyJoinRequest reply, got Party");
    assert!(!text.contains("secret"));
}
