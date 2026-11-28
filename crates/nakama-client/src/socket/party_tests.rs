//! Unit tests of the party lifecycle, data and update requests, against the
//! fake socket transport.

use super::super::test_support::{Fixture, fixture, session};
use crate::realtime::{self, envelope::Message};
use crate::{Error, RealtimeErrorCode, RealtimeEvent};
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

fn party() -> realtime::Party {
    realtime::Party {
        party_id: PARTY.into(),
        open: true,
        max_size: 4,
        ..Default::default()
    }
}

fn sent_envelope(f: &Fixture) -> realtime::Envelope {
    f.fake.sent().remove(0)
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
async fn create_party_sends_every_field_and_returns_party() {
    let reply = party();
    let f = connected(move || Some(Message::Party(reply.clone()))).await;
    let created = f
        .socket
        .create_party(true, 4, r#"{"mode":"duo"}"#, false)
        .await;
    assert_eq!(created, Ok(party()));
    assert_eq!(
        sent_envelope(&f).message,
        Some(Message::PartyCreate(realtime::PartyCreate {
            open: true,
            max_size: 4,
            label: r#"{"mode":"duo"}"#.into(),
            hidden: false,
        }))
    );
}

#[tokio::test]
async fn join_leave_and_close_resolve_on_empty_ack() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.join_party(PARTY).await, Ok(()));
    assert_eq!(f.socket.leave_party(PARTY).await, Ok(()));
    assert_eq!(f.socket.close_party(PARTY).await, Ok(()));
    let id = || PARTY.to_owned();
    let sent: Vec<_> = f.fake.sent().into_iter().map(|e| e.message).collect();
    assert_eq!(
        sent,
        [
            Some(Message::PartyJoin(realtime::PartyJoin { party_id: id() })),
            Some(Message::PartyLeave(realtime::PartyLeave { party_id: id() })),
            Some(Message::PartyClose(realtime::PartyClose { party_id: id() })),
        ]
    );
}

#[tokio::test]
async fn update_party_sends_every_field() {
    let f = connected(|| None).await;
    assert_eq!(
        f.socket.update_party(PARTY, "{}", false, true).await,
        Ok(())
    );
    assert_eq!(
        sent_envelope(&f).message,
        Some(Message::PartyUpdate(realtime::PartyUpdate {
            party_id: PARTY.into(),
            label: "{}".into(),
            open: false,
            hidden: true,
        }))
    );
}

#[tokio::test]
async fn send_party_data_is_a_request_with_cid() {
    let f = connected(|| None).await;
    assert_eq!(f.socket.send_party_data(PARTY, 7, &[1, 2, 3]).await, Ok(()));
    let sent = sent_envelope(&f);
    assert!(!sent.cid.is_empty(), "party data must be a request");
    assert_eq!(
        sent.message,
        Some(Message::PartyDataSend(realtime::PartyDataSend {
            party_id: PARTY.into(),
            op_code: 7,
            data: vec![1, 2, 3],
        }))
    );
}

#[tokio::test]
async fn party_full_is_bad_input() {
    let full = || {
        Some(Message::Error(realtime::Error {
            code: 3,
            message: "Error joining party: party full".into(),
            ..Default::default()
        }))
    };
    let f = connected(full).await;
    assert_eq!(
        f.socket.join_party(PARTY).await,
        Err(Error::Realtime {
            code: RealtimeErrorCode::BadInput,
            message: "Error joining party: party full".into(),
            context: HashMap::new(),
        })
    );
}

#[tokio::test]
async fn party_reply_resolves_and_party_push_is_an_event() {
    let reply = party();
    let mut f = connected(move || Some(Message::Party(reply.clone()))).await;
    f.socket.create_party(true, 4, "", false).await.unwrap();
    assert!(
        matches!(f.events.try_recv(), Ok(RealtimeEvent::Connected)),
        "the reply raised an event"
    );
    assert!(f.events.try_recv().is_err(), "the reply raised an event");

    let pushed = realtime::Party {
        party_id: "p2.nakama".into(),
        ..party()
    };
    f.fake.push(realtime::Envelope {
        cid: String::new(),
        message: Some(Message::Party(pushed.clone())),
    });
    let got = next_event(&mut f, |event| match event {
        RealtimeEvent::Party(party) => Some(party),
        _ => None,
    })
    .await;
    assert_eq!(got, pushed);
}

#[tokio::test]
async fn party_close_and_update_pushes_are_events() {
    let mut f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let close = realtime::PartyClose {
        party_id: PARTY.into(),
    };
    let update = realtime::PartyUpdate {
        party_id: PARTY.into(),
        label: "{}".into(),
        open: true,
        hidden: false,
    };
    for message in [
        Message::PartyClose(close.clone()),
        Message::PartyUpdate(update.clone()),
    ] {
        f.fake.push(realtime::Envelope {
            cid: String::new(),
            message: Some(message),
        });
    }
    let got_close = next_event(&mut f, |event| match event {
        RealtimeEvent::PartyClose(close) => Some(close),
        _ => None,
    })
    .await;
    let got_update = next_event(&mut f, |event| match event {
        RealtimeEvent::PartyUpdate(update) => Some(update),
        _ => None,
    })
    .await;
    assert_eq!((got_close, got_update), (close, update));
}
