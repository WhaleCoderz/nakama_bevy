//! Realtime parties and the party listing against a live Nakama server; run
//! with `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, connected_socket, next_event, no_event, unique};
use nakama_client::api;
use nakama_client::realtime::{
    MatchmakerMatched, Party, PartyClose, PartyMatchmakerTicket, PartyPresenceEvent, UserPresence,
    matchmaker_matched,
};
use nakama_client::{
    Client, Error, GrpcCode, Protocol, RealtimeErrorCode, RealtimeEvent, Session, Socket,
};
use std::collections::HashMap;
use std::fmt::Debug;
use std::time::{Duration, Instant};
use tokio::sync::broadcast::Receiver;

/// How long a test waits to be sure an event does not arrive.
const QUIET: Duration = Duration::from_secs(2);

/// How long a test polls `list_parties` for a new party. The server indexes
/// parties about once a second.
const INDEX_DEADLINE: Duration = Duration::from_secs(5);

/// The pause between two `list_parties` polls.
const POLL: Duration = Duration::from_millis(200);

/// The label `update_party` sets.
const DUO: &str = r#"{"mode":"duo"}"#;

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
    fn user_id(&self) -> String {
        self.session.user_id()
    }

    /// Creates a party of at most two with no label, open or closed.
    async fn create(&self, open: bool) -> Party {
        let created = self.socket.create_party(open, 2, "", false);
        created.await.expect("create_party failed")
    }

    /// The next `Party` snapshot of `party_id`.
    async fn snapshot(&mut self, party_id: &str) -> Party {
        next_event(&mut self.events, |event| match event {
            RealtimeEvent::Party(p) if p.party_id == party_id => Some(p),
            _ => None,
        })
        .await
    }

    /// The next `PartyPresence` of `party_id` whose joins include `user_id`.
    async fn joined(&mut self, party_id: &str, user_id: &str) -> PartyPresenceEvent {
        next_event(&mut self.events, |event| match event {
            RealtimeEvent::PartyPresence(p)
                if p.party_id == party_id && user_ids(&p.joins).contains(&user_id) =>
            {
                Some(p)
            }
            _ => None,
        })
        .await
    }

    /// The next `PartyClose`.
    async fn closed(&mut self) -> PartyClose {
        next_event(&mut self.events, |event| match event {
            RealtimeEvent::PartyClose(c) => Some(c),
            _ => None,
        })
        .await
    }

    /// The next `MatchmakerMatched`.
    async fn matched(&mut self) -> MatchmakerMatched {
        next_event(&mut self.events, |event| match event {
            RealtimeEvent::MatchmakerMatched(m) => Some(m),
            _ => None,
        })
        .await
    }

    /// Asserts that no `PartyMatchmakerTicket` or `MatchmakerMatched`
    /// arrives within [`QUIET`].
    async fn no_ticket_event(&mut self) {
        no_event(&mut self.events, QUIET, |event| match event {
            RealtimeEvent::PartyMatchmakerTicket(_) | RealtimeEvent::MatchmakerMatched(_) => {
                Some(())
            }
            _ => None,
        })
        .await;
    }
}

/// The user ids in `presences`, in order.
fn user_ids(presences: &[UserPresence]) -> Vec<&str> {
    presences.iter().map(|p| p.user_id.as_str()).collect()
}

/// Asserts `Error::Realtime` with `BadInput` and exactly `message`.
fn assert_bad_input<T: Debug>(result: Result<T, Error>, message: &str) {
    match result {
        Err(Error::Realtime {
            code, message: got, ..
        }) if code == RealtimeErrorCode::BadInput && got == message => {}
        other => panic!("expected BadInput {message:?}, got {other:?}"),
    }
}

/// Adds `party_id` to the matchmaker for exactly `count` players with query
/// `*` and no properties.
async fn add_ticket(socket: &Socket, party_id: &str, count: i32) -> PartyMatchmakerTicket {
    socket
        .add_matchmaker_party(
            party_id,
            count,
            count,
            "*",
            HashMap::new(),
            HashMap::new(),
            None,
        )
        .await
        .expect("add_matchmaker_party failed")
}

/// Adds `party_id` to the matchmaker for exactly two players in `room`. The
/// query matches only tickets with the same `room` property: the server does
/// not check matches both ways by default, so a `*` query would take other
/// test binaries' two-player tickets.
async fn add_room_ticket(socket: &Socket, party_id: &str, room: &str) -> PartyMatchmakerTicket {
    let properties = HashMap::from([("room".to_owned(), room.to_owned())]);
    let query = format!("+properties.room:{room}");
    socket
        .add_matchmaker_party(party_id, 2, 2, &query, properties, HashMap::new(), None)
        .await
        .expect("add_matchmaker_party failed")
}

/// Polls `list_parties(Some(limit), Some(true), Some(query), None)` as
/// `member` until `done` accepts a page, for up to [`INDEX_DEADLINE`], and
/// returns that page.
async fn poll_parties(
    member: &Member,
    limit: i32,
    query: &str,
    done: impl Fn(&api::PartyList) -> bool,
) -> api::PartyList {
    let deadline = Instant::now() + INDEX_DEADLINE;
    loop {
        let list = member
            .client
            .list_parties(&member.session, Some(limit), Some(true), Some(query), None)
            .await
            .unwrap();
        if done(&list) {
            return list;
        }
        assert!(
            Instant::now() < deadline,
            "not listed in {INDEX_DEADLINE:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

/// A label `{"tag":"<unique>"}` and the query that matches only it. Bluge
/// reads `-` as an operator, so the tag has none.
fn tagged_label() -> (String, String) {
    let tag = unique("tag").replace('-', "");
    (format!(r#"{{"tag":"{tag}"}}"#), format!("+label.tag:{tag}"))
}

/// A leads a new open party of two and B joined it. Returns them with the
/// party and B's presence as A received it.
async fn party_of_two(protocol: Protocol) -> (Member, Member, Party, UserPresence) {
    let mut a = member(protocol).await;
    let mut b = member(protocol).await;
    let party = a.create(true).await;
    b.socket.join_party(&party.party_id).await.unwrap();
    b.snapshot(&party.party_id).await;
    let joined = a.joined(&party.party_id, &b.user_id()).await;
    let presence = joined.joins[0].clone();
    (a, b, party, presence)
}

/// B sends op 3 `[9, 8]` to the party; A receives it and B does not.
async fn exchange_party_data(protocol: Protocol) {
    let (mut a, mut b, party, b_presence) = party_of_two(protocol).await;

    b.socket
        .send_party_data(&party.party_id, 3, &[9, 8])
        .await
        .unwrap();

    let data = next_event(&mut a.events, |event| match event {
        RealtimeEvent::PartyData(d) => Some(d),
        _ => None,
    })
    .await;
    assert_eq!(data.party_id, party.party_id);
    assert_eq!(data.op_code, 3);
    assert_eq!(data.data, [9, 8]);
    assert_eq!(data.presence, Some(b_presence));
    no_event(&mut b.events, QUIET, |event| match event {
        RealtimeEvent::PartyData(d) => Some(d),
        _ => None,
    })
    .await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn open_party_join_gives_snapshot_and_presence() {
    let mut a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let (a_id, b_id) = (a.user_id(), b.user_id());

    let created = a.create(true).await;

    let leader = created.leader.clone().expect("Party.leader is set");
    assert_eq!(leader.user_id, a_id);
    assert_eq!(created.self_, Some(leader.clone()));
    assert_eq!(created.presences, std::slice::from_ref(&leader));
    assert!(created.open);
    assert!(!created.hidden);
    assert_eq!(created.max_size, 2);
    assert_eq!(created.label, "");

    b.socket.join_party(&created.party_id).await.unwrap();

    let snapshot = b.snapshot(&created.party_id).await;
    assert_eq!(snapshot.leader, Some(leader.clone()));
    let self_b = snapshot.self_.clone().expect("Party.self_ is set");
    assert_eq!(self_b.user_id, b_id);
    assert_eq!(snapshot.presences, [leader, self_b.clone()]);
    assert!(snapshot.open);
    assert_eq!(snapshot.max_size, 2);
    let joined = a.joined(&created.party_id, &b_id).await;
    assert_eq!(joined.joins, [self_b]);
    assert!(joined.leaves.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn closed_party_request_then_accept() {
    let mut a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let b_id = b.user_id();
    let party = a.create(false).await;

    b.socket.join_party(&party.party_id).await.unwrap();

    let request = next_event(&mut a.events, |event| match event {
        RealtimeEvent::PartyJoinRequest(r) => Some(r),
        _ => None,
    })
    .await;
    assert_eq!(request.party_id, party.party_id);
    assert_eq!(user_ids(&request.presences), [b_id.as_str()]);
    let listed = a.socket.list_party_join_requests(&party.party_id).await;
    assert_eq!(listed.unwrap(), request);

    let presence = &request.presences[0];
    a.socket
        .accept_party_member(&party.party_id, presence)
        .await
        .unwrap();

    let snapshot = b.snapshot(&party.party_id).await;
    assert_eq!(snapshot.leader, party.leader);
    assert_eq!(snapshot.self_.as_ref(), Some(presence));
    assert!(!snapshot.open);
    let joined = a.joined(&party.party_id, &b_id).await;
    assert_eq!(joined.joins, std::slice::from_ref(presence));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rejected_request_gets_no_event() {
    let mut a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let party = a.create(false).await;
    b.socket.join_party(&party.party_id).await.unwrap();
    let request = next_event(&mut a.events, |event| match event {
        RealtimeEvent::PartyJoinRequest(r) => Some(r),
        _ => None,
    })
    .await;

    a.socket
        .remove_party_member(&party.party_id, &request.presences[0])
        .await
        .unwrap();

    let listed = a.socket.list_party_join_requests(&party.party_id).await;
    assert!(listed.unwrap().presences.is_empty());
    no_event(&mut b.events, QUIET, |event| match event {
        RealtimeEvent::Party(_) | RealtimeEvent::PartyClose(_) => Some(()),
        _ => None,
    })
    .await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn removed_member_gets_party_close() {
    let (mut a, mut b, party, b_presence) = party_of_two(Protocol::Protobuf).await;

    a.socket
        .remove_party_member(&party.party_id, &b_presence)
        .await
        .unwrap();

    assert_eq!(b.closed().await.party_id, party.party_id);
    let left = next_event(&mut a.events, |event| match event {
        RealtimeEvent::PartyPresence(p) if !p.leaves.is_empty() => Some(p),
        _ => None,
    })
    .await;
    assert_eq!(left.party_id, party.party_id);
    assert_eq!(left.leaves, [b_presence]);
    assert!(left.joins.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn promote_pushes_leader_and_old_leader_loses_rights() {
    let (mut a, mut b, party, b_presence) = party_of_two(Protocol::Protobuf).await;

    a.socket
        .promote_party_member(&party.party_id, &b_presence)
        .await
        .unwrap();

    for events in [&mut a.events, &mut b.events] {
        let leader = next_event(events, |event| match event {
            RealtimeEvent::PartyLeader(l) => Some(l),
            _ => None,
        })
        .await;
        assert_eq!(leader.party_id, party.party_id);
        assert_eq!(leader.presence.as_ref(), Some(&b_presence));
    }
    let result = a.socket.close_party(&party.party_id).await;
    assert_bad_input(result, "Error closing party: party leader only");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn party_data_reaches_others_not_the_sender() {
    exchange_party_data(Protocol::Protobuf).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn json_party_data_round_trip() {
    exchange_party_data(Protocol::Json).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn update_party_pushes_to_everyone() {
    let (mut a, mut b, party, _) = party_of_two(Protocol::Protobuf).await;

    a.socket
        .update_party(&party.party_id, DUO, true, false)
        .await
        .unwrap();

    for events in [&mut a.events, &mut b.events] {
        let update = next_event(events, |event| match event {
            RealtimeEvent::PartyUpdate(u) => Some(u),
            _ => None,
        })
        .await;
        assert_eq!(update.party_id, party.party_id);
        assert_eq!(update.label, DUO);
        assert!(update.open);
        assert!(!update.hidden);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn hidden_party_with_label_is_rejected() {
    let a = member(Protocol::Protobuf).await;
    let party = a.create(true).await;

    let result = a
        .socket
        .update_party(&party.party_id, DUO, true, true)
        .await;

    let message = "Error updating party: party is hidden and label is not empty, invalid operation";
    assert_bad_input(result, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn matchmaker_ticket_reaches_members_and_is_removed() {
    // Two members for two players: no other test's ticket fits beside it.
    let (a, mut b, party, _) = party_of_two(Protocol::Protobuf).await;

    let ticket = add_ticket(&a.socket, &party.party_id, 2).await;

    assert_eq!(ticket.party_id, party.party_id);
    assert!(!ticket.ticket.is_empty());
    let pushed = next_event(&mut b.events, |event| match event {
        RealtimeEvent::PartyMatchmakerTicket(t) => Some(t),
        _ => None,
    })
    .await;
    assert_eq!(pushed, ticket);
    let removed = a
        .socket
        .remove_matchmaker_party(&party.party_id, &ticket.ticket);
    removed.await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn membership_change_drops_tickets() {
    let mut a = member(Protocol::Protobuf).await;
    let mut b = member(Protocol::Protobuf).await;
    let party = a.create(true).await;
    // Three players: no other test's ticket wants that count.
    let ticket = add_ticket(&a.socket, &party.party_id, 3).await;

    b.socket.join_party(&party.party_id).await.unwrap();

    b.snapshot(&party.party_id).await;
    tokio::join!(a.no_ticket_event(), b.no_ticket_event());
    let result = a
        .socket
        .remove_matchmaker_party(&party.party_id, &ticket.ticket)
        .await;
    assert_bad_input(result, "Error closing party: matchmaker ticket not found");
}

/// The `(user_id, party_id)` of every user in `matched`, sorted.
fn user_parties(matched: &MatchmakerMatched) -> Vec<(String, String)> {
    let mut pairs: Vec<_> = matched
        .users
        .iter()
        .map(|u| {
            let user_id = u.presence.as_ref().map(|p| p.user_id.clone());
            (user_id.unwrap_or_default(), u.party_id.clone())
        })
        .collect();
    pairs.sort();
    pairs
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn two_parties_are_matched() {
    let mut a = member(Protocol::Protobuf).await;
    let mut c = member(Protocol::Protobuf).await;
    let (party_a, party_c) = (a.create(true).await, c.create(true).await);
    let mut expected = vec![
        (a.user_id(), party_a.party_id.clone()),
        (c.user_id(), party_c.party_id.clone()),
    ];
    expected.sort();
    let room = unique("room").replace('-', "");

    let (ticket_a, ticket_c) = tokio::join!(
        add_room_ticket(&a.socket, &party_a.party_id, &room),
        add_room_ticket(&c.socket, &party_c.party_id, &room),
    );

    let (matched_a, matched_c) = tokio::join!(a.matched(), c.matched());
    assert_eq!(matched_a.ticket, ticket_a.ticket);
    assert_eq!(matched_c.ticket, ticket_c.ticket);
    assert_eq!(user_parties(&matched_a), expected);
    assert_eq!(user_parties(&matched_c), expected);
    let self_a = matched_a.self_.as_ref().map(|u| &*u.party_id);
    assert_eq!(self_a, Some(party_a.party_id.as_str()));
    let self_c = matched_c.self_.as_ref().map(|u| &*u.party_id);
    assert_eq!(self_c, Some(party_c.party_id.as_str()));
    assert!(matches!(
        matched_a.id,
        Some(matchmaker_matched::Id::Token(_))
    ));
    assert_eq!(matched_a.id, matched_c.id);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn close_party_pushes_to_all() {
    let (mut a, mut b, party, _) = party_of_two(Protocol::Protobuf).await;

    a.socket.close_party(&party.party_id).await.unwrap();

    assert_eq!(a.closed().await.party_id, party.party_id);
    assert_eq!(b.closed().await.party_id, party.party_id);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn max_size_zero_rejects_every_join() {
    let a = member(Protocol::Protobuf).await;
    let b = member(Protocol::Protobuf).await;
    let party = a.socket.create_party(true, 0, "", false).await.unwrap();
    assert_eq!(party.max_size, 0);

    let result = b.socket.join_party(&party.party_id).await;

    assert_bad_input(result, "Error joining party: party full");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn leave_party_when_not_a_member_still_acks() {
    let a = member(Protocol::Protobuf).await;
    let b = member(Protocol::Protobuf).await;
    let party = a.create(true).await;

    let result = b.socket.leave_party(&party.party_id).await;

    assert_eq!(result, Ok(()));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_parties_finds_open_by_label_and_never_hidden() {
    let a = member(Protocol::Protobuf).await;
    let (label, query) = tagged_label();
    // Created first, so the index holds it once it holds the open one. Only
    // `update_party` rejects a hidden party with a label; creating one works.
    let hidden = a.socket.create_party(true, 2, &label, true).await.unwrap();
    assert!(hidden.hidden);
    assert_eq!(hidden.label, label);
    let open = a.socket.create_party(true, 2, &label, false).await.unwrap();

    let listed = poll_parties(&a, 10, &query, |list| {
        let ids: Vec<&str> = list.parties.iter().map(|p| &*p.party_id).collect();
        assert!(!ids.contains(&hidden.party_id.as_str()), "listed {ids:?}");
        !ids.is_empty()
    })
    .await;

    let expected = api::Party {
        party_id: open.party_id,
        open: true,
        hidden: false,
        max_size: 2,
        label,
    };
    assert_eq!(listed.parties, [expected]);
    assert_eq!(listed.cursor, "");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_parties_cursor_pages_only_with_its_own_filters() {
    let a = member(Protocol::Protobuf).await;
    let (label, query) = tagged_label();
    let first = a.socket.create_party(true, 2, &label, false).await.unwrap();
    let second = a.socket.create_party(true, 2, &label, false).await.unwrap();
    // A cursor appears once both parties are indexed.
    let page = poll_parties(&a, 1, &query, |list| !list.cursor.is_empty()).await;
    let next_page = |query: &str| {
        let cursor = Some(page.cursor.as_str());
        a.client
            .list_parties(&a.session, Some(1), Some(true), Some(query), cursor)
    };

    let next = next_page(&query).await.unwrap();

    let mut listed: Vec<&str> = page
        .parties
        .iter()
        .chain(&next.parties)
        .map(|p| &*p.party_id)
        .collect();
    listed.sort_unstable();
    let mut expected = [first.party_id.as_str(), second.party_id.as_str()];
    expected.sort_unstable();
    assert_eq!(listed, expected);
    assert_eq!(next.cursor, "");
    // The cursor's own `limit` and `open`, with another query.
    let other = next_page("+label.tag:other").await;
    assert_api_error_message(other, 500, GrpcCode::Internal, "Error listing matches.");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_parties_limit_out_of_range_is_invalid() {
    let client = common::client();
    let session = common::device_session(&client).await;
    let message = "Invalid limit - limit must be between 1 and 100.";

    for limit in [0, 101] {
        let result = client
            .list_parties(&session, Some(limit), None, None, None)
            .await;

        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn presence_missing_a_field_is_invalid() {
    let (a, _b, party, b_presence) = party_of_two(Protocol::Protobuf).await;
    let id = &party.party_id;
    let partial = [
        UserPresence {
            user_id: String::new(),
            ..b_presence.clone()
        },
        UserPresence {
            session_id: String::new(),
            ..b_presence.clone()
        },
        UserPresence {
            username: String::new(),
            ..b_presence
        },
    ];

    for presence in &partial {
        let promote = a.socket.promote_party_member(id, presence).await;
        assert_bad_input(promote, "Invalid presence");
        let accept = a.socket.accept_party_member(id, presence).await;
        assert_bad_input(accept, "Invalid presence");
        let remove = a.socket.remove_party_member(id, presence).await;
        assert_bad_input(remove, "Invalid presence");
    }
}
