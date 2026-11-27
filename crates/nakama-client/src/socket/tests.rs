//! Unit tests of [`Socket`] and its driver, against the fake socket transport.

use super::test_support::{envelope, fixture, fixture_with, session};
use super::url::socket_url;
use super::*;
use crate::client::fixtures::{FAR_FUTURE, REFRESH_PATH, paths, session_expiring_in};
use crate::realtime::{self, envelope::Message};
use crate::testing::FakeSocketTransport;
use crate::transport::Frame;
use crate::{Client, ClientConfig, Error, RealtimeErrorCode, Session, SessionData};
use futures::FutureExt;
use std::time::Duration;
use tokio::sync::broadcast;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

/// Upper bound on anything a test waits for, so a bug fails instead of hanging.
const WAIT: Duration = Duration::from_secs(5);

fn url(session: &Session, create_status: bool) -> String {
    socket_url(
        &ClientConfig::default(),
        &session.token(),
        create_status,
        Protocol::Protobuf,
    )
}

fn match_create() -> Message {
    Message::MatchCreate(realtime::MatchCreate::default())
}

fn match_reply(match_id: &str) -> Message {
    Message::Match(realtime::Match {
        match_id: match_id.into(),
        ..Default::default()
    })
}

fn match_data(op_code: i64) -> Message {
    Message::MatchData(realtime::MatchData {
        match_id: "m1".into(),
        op_code,
        ..Default::default()
    })
}

/// Answers every ping with a pong of the same cid.
fn answer_pings(fake: &FakeSocketTransport) {
    fake.on_send(|sent| match sent.message {
        Some(Message::Ping(_)) => vec![envelope(&sent.cid, Message::Pong(realtime::Pong {}))],
        _ => vec![],
    });
}

fn normal_closure() -> DisconnectInfo {
    DisconnectInfo {
        code: close_code::NORMAL_CLOSURE,
        reason: String::new(),
        remote: false,
    }
}

async fn next_event(events: &mut broadcast::Receiver<RealtimeEvent>) -> RealtimeEvent {
    tokio::time::timeout(WAIT, events.recv())
        .await
        .expect("no event in time")
        .expect("event channel failed")
}

/// Every event until the channel closes, which happens once every `Socket`
/// clone is dropped and the driver has ended.
async fn events_until_closed(mut events: broadcast::Receiver<RealtimeEvent>) -> Vec<RealtimeEvent> {
    let mut seen = Vec::new();
    loop {
        let next = tokio::time::timeout(WAIT, events.recv()).await;
        match next.expect("the event channel never closed") {
            Ok(event) => seen.push(event),
            Err(RecvError::Closed) => return seen,
            Err(RecvError::Lagged(n)) => panic!("lagged by {n}"),
        }
    }
}

fn disconnects(events: &[RealtimeEvent]) -> Vec<DisconnectInfo> {
    events
        .iter()
        .filter_map(|event| match event {
            RealtimeEvent::Disconnected(info) => Some(info.clone()),
            _ => None,
        })
        .collect()
}

async fn wait_until(condition: impl Fn() -> bool) {
    let polled = async {
        while !condition() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(WAIT, polled)
        .await
        .expect("condition never held");
}

#[tokio::test]
async fn connect_sends_token_status_and_format_in_url() {
    let mut f = fixture();
    let session = session();
    assert_eq!(f.socket.connect(&session, true).await, Ok(()));
    let connects = f.fake.connects();
    assert_eq!(connects.len(), 1);
    assert_eq!(connects[0].url, url(&session, true));
    assert_eq!(connects[0].timeout, DEFAULT_CONNECT_TIMEOUT);
    assert!(matches!(
        next_event(&mut f.events).await,
        RealtimeEvent::Connected
    ));
    assert!(f.socket.is_connected());
    assert!(
        f.http.requests().is_empty(),
        "a fresh session is not refreshed"
    );
}

#[tokio::test]
async fn connect_refreshes_an_expiring_session_first() {
    let f = fixture();
    let session = session_expiring_in(5, FAR_FUTURE);
    let expiring = session.token();
    assert_eq!(f.socket.connect(&session, true).await, Ok(()));
    assert_eq!(paths(&f.http), [REFRESH_PATH]);
    assert_ne!(session.token(), expiring);
    assert_eq!(f.fake.connects()[0].url, url(&session, true));
}

#[tokio::test]
async fn connect_twice_is_already_connected() {
    let f = fixture();
    let session = session();
    assert_eq!(f.socket.connect(&session, true).await, Ok(()));
    assert_eq!(
        f.socket.connect(&session, true).await,
        Err(Error::AlreadyConnected)
    );
    assert_eq!(f.fake.connects().len(), 1);
    assert!(f.socket.is_connected());
}

#[tokio::test]
async fn failed_connect_leaves_the_socket_disconnected() {
    let mut f = fixture();
    let session = session();
    f.fake.fail_next_connect(Error::Timeout);
    assert_eq!(f.socket.connect(&session, true).await, Err(Error::Timeout));
    assert!(!f.socket.is_connected());
    assert_eq!(f.events.try_recv().err(), Some(TryRecvError::Empty));
    assert_eq!(f.socket.connect(&session, true).await, Ok(()));
    assert!(f.socket.is_connected());
}

#[tokio::test]
async fn connect_keeps_an_expiring_token_when_auto_refresh_is_off() {
    let f = fixture();
    let config = ClientConfig {
        auto_refresh: false,
        ..ClientConfig::default()
    };
    let client = Client::with_transport(config, f.http.clone());
    let socket = client.create_socket_with_transport(SocketConfig::default(), f.fake.clone());
    let session = session_expiring_in(5, FAR_FUTURE);
    assert_eq!(socket.connect(&session, true).await, Ok(()));
    assert!(f.http.requests().is_empty());
    assert_eq!(f.fake.connects()[0].url, url(&session, true));
}

#[tokio::test]
async fn failed_refresh_fails_the_connect_before_dialing() {
    let f = fixture();
    let session = session_expiring_in(5, -10);
    assert_eq!(
        f.socket.connect(&session, true).await,
        Err(Error::SessionExpired)
    );
    assert!(f.fake.connects().is_empty());
    assert!(!f.socket.is_connected());
    assert_eq!(
        f.socket
            .connect(&session_expiring_in(3600, FAR_FUTURE), true)
            .await,
        Ok(())
    );
}

#[tokio::test]
async fn request_before_connect_is_not_connected() {
    let f = fixture();
    assert_eq!(
        f.socket.ping().now_or_never(),
        Some(Err(Error::NotConnected))
    );
    assert!(!f.socket.is_connected());
}

/// The connect is slow; requests and a second connect made meanwhile fail at
/// once. The transport's delay runs on the client's own runtime, whose clock a
/// paused test clock does not control, so this test runs in real time.
#[tokio::test]
async fn request_while_connecting_is_not_connected() {
    let f = fixture();
    let session = session();
    f.fake.delay_next_connect(Duration::from_secs(1));
    let connecting = tokio::spawn(f.socket.connect(&session, true));
    wait_until(|| !f.fake.connects().is_empty()).await;

    assert_eq!(
        f.socket.ping().now_or_never(),
        Some(Err(Error::NotConnected))
    );
    assert_eq!(
        f.socket.connect(&session, true).await,
        Err(Error::AlreadyConnected)
    );
    assert!(!f.socket.is_connected());

    assert_eq!(connecting.await.unwrap(), Ok(()));
    assert!(f.socket.is_connected());
    assert_eq!(f.fake.connects().len(), 1);
}

#[tokio::test]
async fn reply_resolves_the_request_with_its_cid() {
    let f = fixture();
    answer_pings(&f.fake);
    f.socket.connect(&session(), true).await.unwrap();
    assert_eq!(f.socket.ping().await, Ok(()));
    assert_eq!(f.socket.ping().await, Ok(()));
    let cids: Vec<String> = f.fake.sent().into_iter().map(|e| e.cid).collect();
    assert_eq!(cids, ["1", "2"]);
}

#[tokio::test]
async fn realtime_error_reply_becomes_error_realtime() {
    let f = fixture();
    f.fake.on_send(|sent| {
        let error = realtime::Error {
            code: 3,
            message: "bad input".into(),
            context: [("field".into(), "name".into())].into(),
        };
        vec![envelope(&sent.cid, Message::Error(error))]
    });
    f.socket.connect(&session(), true).await.unwrap();
    assert_eq!(
        f.socket.request(match_create()).await,
        Err(Error::Realtime {
            code: RealtimeErrorCode::BadInput,
            message: "bad input".into(),
            context: [("field".into(), "name".into())].into(),
        })
    );
}

#[tokio::test]
async fn unknown_cid_is_ignored() {
    let mut f = fixture();
    answer_pings(&f.fake);
    f.socket.connect(&session(), true).await.unwrap();
    f.fake
        .push(envelope("999", Message::Pong(realtime::Pong {})));
    assert_eq!(f.socket.ping().await, Ok(()));
    assert!(matches!(f.events.try_recv(), Ok(RealtimeEvent::Connected)));
    assert_eq!(f.events.try_recv().err(), Some(TryRecvError::Empty));
}

#[tokio::test]
async fn push_without_cid_is_broadcast() {
    let mut f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    assert!(matches!(
        next_event(&mut f.events).await,
        RealtimeEvent::Connected
    ));
    f.fake.push(envelope("", match_data(7)));
    match next_event(&mut f.events).await {
        RealtimeEvent::MatchData(data) => {
            assert_eq!(data.match_id, "m1");
            assert_eq!(data.op_code, 7);
        }
        other => panic!("expected MatchData, got {other:?}"),
    }
}

/// An `Error` with no `cid` answers no request; it reaches the game as an
/// event, code and message intact.
#[tokio::test]
async fn error_push_without_cid_becomes_an_error_event() {
    let mut f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    assert!(matches!(
        next_event(&mut f.events).await,
        RealtimeEvent::Connected
    ));
    let error = realtime::Error {
        code: 3,
        message: "bad input".into(),
        context: [("field".into(), "name".into())].into(),
    };
    f.fake.push(envelope("", Message::Error(error.clone())));
    match next_event(&mut f.events).await {
        RealtimeEvent::Error(pushed) => {
            assert_eq!(pushed.code, 3);
            assert_eq!(pushed.message, "bad input");
            assert_eq!(pushed, error);
        }
        other => panic!("expected Error, got {other:?}"),
    }
    assert!(f.socket.is_connected());
}

#[tokio::test]
async fn unknown_push_and_malformed_frame_keep_socket_up() {
    let mut f = fixture();
    answer_pings(&f.fake);
    f.socket.connect(&session(), true).await.unwrap();
    f.fake
        .push(envelope("", Message::ChannelMessage(Default::default())));
    f.fake.push_frame(Frame::Text("junk".into()));
    f.fake.push_frame(Frame::Binary(vec![0xff, 0xff]));
    assert_eq!(f.socket.ping().await, Ok(()));
    assert!(f.socket.is_connected());
    assert!(matches!(f.events.try_recv(), Ok(RealtimeEvent::Connected)));
    assert_eq!(f.events.try_recv().err(), Some(TryRecvError::Empty));
}

/// Drives `request` with `MatchCreate`, not `ping`, whose wait the heartbeat
/// changes (ruling R2).
#[tokio::test]
async fn request_times_out_and_late_reply_is_ignored() {
    let mut f = fixture_with(SocketConfig {
        request_timeout: Duration::from_millis(50),
        ..SocketConfig::default()
    });
    f.socket.connect(&session(), true).await.unwrap();
    assert_eq!(f.socket.request(match_create()).await, Err(Error::Timeout));

    f.fake.push(envelope("1", match_reply("late")));
    f.fake
        .on_send(|sent| vec![envelope(&sent.cid, match_reply("fresh"))]);
    assert_eq!(
        f.socket.request(match_create()).await,
        Ok(envelope("2", match_reply("fresh")))
    );
    assert!(matches!(f.events.try_recv(), Ok(RealtimeEvent::Connected)));
    assert_eq!(f.events.try_recv().err(), Some(TryRecvError::Empty));
}

/// A request's deadline is capped, so a huge timeout cannot overflow
/// `Instant` and panic the driver.
#[tokio::test]
async fn maximum_request_timeout_still_gets_the_reply() {
    let f = fixture_with(SocketConfig {
        request_timeout: Duration::MAX,
        ..SocketConfig::default()
    });
    f.fake
        .on_send(|sent| vec![envelope(&sent.cid, match_reply("m1"))]);
    f.socket.connect(&session(), true).await.unwrap();
    let reply = tokio::time::timeout(WAIT, f.socket.request(match_create())).await;
    assert_eq!(reply, Ok(Ok(envelope("1", match_reply("m1")))));
    assert!(f.socket.is_connected());
}

/// The paused-clock heartbeat tests are in `driver_tests.rs`; this one checks
/// that the socket hands the driver its `heartbeat_interval`, in real time.
#[tokio::test]
async fn ping_without_pong_disconnects_with_heartbeat_failure() {
    let f = fixture_with(SocketConfig {
        heartbeat_interval: Some(Duration::from_millis(50)),
        ..SocketConfig::default()
    });
    f.socket.connect(&session(), true).await.unwrap();
    let info = DisconnectInfo {
        code: close_code::HEARTBEAT_FAILURE,
        reason: "Heartbeat failure".into(),
        remote: false,
    };
    let ping = tokio::time::timeout(WAIT, f.socket.ping()).await;
    assert_eq!(ping, Ok(Err(Error::Disconnected(info.clone()))));
    assert!(!f.socket.is_connected());

    drop(f.socket);
    assert_eq!(disconnects(&events_until_closed(f.events).await), [info]);
}

#[tokio::test]
async fn server_close_fails_pending_and_emits_disconnected_once() {
    let f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let pending = tokio::spawn(f.socket.request(match_create()));
    wait_until(|| f.fake.sent().len() == 1).await;

    f.fake.close_from_server(1001, "going away");
    let info = DisconnectInfo {
        code: 1001,
        reason: "going away".into(),
        remote: true,
    };
    assert_eq!(
        pending.await.unwrap(),
        Err(Error::Disconnected(info.clone()))
    );
    assert!(!f.socket.is_connected());

    drop(f.socket);
    assert_eq!(disconnects(&events_until_closed(f.events).await), [info]);
}

#[tokio::test]
async fn broken_connection_reports_transport_error_4001() {
    let f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let pending = tokio::spawn(f.socket.request(match_create()));
    wait_until(|| f.fake.sent().len() == 1).await;

    f.fake.break_connection();
    let info = DisconnectInfo {
        code: close_code::TRANSPORT_ERROR,
        reason: Error::Transport("connection broken".into()).to_string(),
        remote: false,
    };
    assert_eq!(
        pending.await.unwrap(),
        Err(Error::Disconnected(info.clone()))
    );
    assert!(!f.socket.is_connected());

    drop(f.socket);
    assert_eq!(disconnects(&events_until_closed(f.events).await), [info]);
}

#[tokio::test]
async fn disconnect_with_requests_in_flight() {
    let f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let first = tokio::spawn(f.socket.request(match_create()));
    let second = tokio::spawn(f.socket.request(match_create()));
    wait_until(|| f.fake.sent().len() == 2).await;

    assert_eq!(f.socket.disconnect().await, Ok(()));
    assert!(!f.socket.is_connected());
    let expected = Err(Error::Disconnected(normal_closure()));
    assert_eq!(first.await.unwrap(), expected);
    assert_eq!(second.await.unwrap(), expected);
    assert_eq!(
        f.fake.sent_frames().last(),
        Some(&Frame::Close {
            code: 1000,
            reason: String::new()
        })
    );
    assert_eq!(f.socket.disconnect().await, Err(Error::NotConnected));

    drop(f.socket);
    let events = events_until_closed(f.events).await;
    assert_eq!(disconnects(&events), [normal_closure()]);
}

#[tokio::test]
async fn disconnect_before_connect_is_not_connected() {
    let f = fixture();
    assert_eq!(f.socket.disconnect().await, Err(Error::NotConnected));
}

#[tokio::test]
async fn dropping_last_socket_closes_with_1000() {
    let f = fixture();
    answer_pings(&f.fake);
    f.socket.connect(&session(), true).await.unwrap();
    let other = f.socket.clone();
    drop(f.socket);
    assert!(other.is_connected());
    assert_eq!(other.ping().await, Ok(()));

    drop(other);
    let events = events_until_closed(f.events).await;
    assert_eq!(disconnects(&events), [normal_closure()]);
    assert_eq!(
        f.fake.sent_frames().last(),
        Some(&Frame::Close {
            code: 1000,
            reason: String::new()
        })
    );
}

/// The client owns its runtime here, and the socket holds its last handle.
#[tokio::test]
async fn dropping_the_socket_after_the_client_still_closes_with_1000() {
    let f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    drop(f.client);
    drop(f.socket);
    let events = events_until_closed(f.events).await;
    assert_eq!(disconnects(&events), [normal_closure()]);
    assert_eq!(
        f.fake.sent_frames().last(),
        Some(&Frame::Close {
            code: 1000,
            reason: String::new()
        })
    );
}

#[tokio::test]
async fn reconnect_reuses_last_session_and_status() {
    let mut f = fixture();
    let session = session();
    f.socket.connect(&session, false).await.unwrap();
    f.fake.close_from_server(1000, "");
    while !matches!(
        next_event(&mut f.events).await,
        RealtimeEvent::Disconnected(_)
    ) {}

    // By the time the game reconnects, the token is about to expire.
    let expiring = session_expiring_in(5, FAR_FUTURE);
    session.replace(SessionData::clone(&expiring.data()));
    assert_eq!(f.socket.reconnect().await, Ok(()));

    assert_eq!(paths(&f.http), [REFRESH_PATH]);
    assert_ne!(session.token(), expiring.token());
    let connects = f.fake.connects();
    assert_eq!(connects.len(), 2);
    assert_eq!(connects[1].url, url(&session, false));
    assert!(f.socket.is_connected());
}

#[tokio::test]
async fn reconnect_before_connect_is_not_connected() {
    let f = fixture();
    assert_eq!(f.socket.reconnect().await, Err(Error::NotConnected));
    assert!(f.fake.connects().is_empty());
}

#[tokio::test]
async fn lagging_receiver_does_not_block_the_socket() {
    let mut f = fixture_with(SocketConfig {
        event_capacity: 2,
        ..SocketConfig::default()
    });
    answer_pings(&f.fake);
    f.socket.connect(&session(), true).await.unwrap();
    for op_code in 0..5 {
        f.fake.push(envelope("", match_data(op_code)));
    }
    assert_eq!(f.socket.ping().await, Ok(()));
    // `Connected` and five pushes went into a channel that holds two.
    assert_eq!(f.events.recv().await.err(), Some(RecvError::Lagged(4)));
    assert!(matches!(
        f.events.recv().await,
        Ok(RealtimeEvent::MatchData(data)) if data.op_code == 3
    ));
}

#[tokio::test]
async fn zero_event_capacity_is_raised_to_one() {
    let mut f = fixture_with(SocketConfig {
        event_capacity: 0,
        ..SocketConfig::default()
    });
    f.socket.connect(&session(), true).await.unwrap();
    assert!(matches!(
        next_event(&mut f.events).await,
        RealtimeEvent::Connected
    ));
}

#[tokio::test]
async fn send_unacked_writes_an_envelope_without_cid() {
    let f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let data = Message::MatchDataSend(realtime::MatchDataSend {
        match_id: "m1".into(),
        op_code: 2,
        ..Default::default()
    });
    assert_eq!(f.socket.send_unacked(data.clone()).await, Ok(()));
    assert_eq!(f.fake.sent(), [envelope("", data)]);
}

fn match_data_send(op_code: i64) -> Message {
    Message::MatchDataSend(realtime::MatchDataSend {
        match_id: "m1".into(),
        op_code,
        ..Default::default()
    })
}

/// Final review Important 1 (ruling R22): each method queues its frame when
/// it is called, so the order the futures are polled in cannot reorder the
/// frames. The futures are polled last to first.
#[tokio::test]
async fn frames_leave_in_call_order_not_poll_order() {
    let f = fixture();
    f.fake.on_send(|sent| match sent.message {
        Some(Message::MatchCreate(_)) => vec![envelope(&sent.cid, match_reply("m1"))],
        _ => vec![],
    });
    f.socket.connect(&session(), true).await.unwrap();
    let first = f.socket.send_unacked(match_data_send(1));
    let second = f.socket.request(match_create());
    let third = f.socket.send_unacked(match_data_send(3));

    assert_eq!(third.await, Ok(()));
    assert_eq!(second.await, Ok(envelope("1", match_reply("m1"))));
    assert_eq!(first.await, Ok(()));
    let expected = [
        envelope("", match_data_send(1)),
        envelope("1", match_create()),
        envelope("", match_data_send(3)),
    ];
    assert_eq!(f.fake.sent(), expected);
}

/// `send_match_data(a)` then `disconnect()`: the frame goes out before the
/// close, even when the disconnect is awaited first.
#[tokio::test]
async fn send_then_disconnect_writes_the_frame_before_the_close() {
    let f = fixture();
    f.socket.connect(&session(), true).await.unwrap();
    let sent = f.socket.send_match_data("m1", 1, b"a", &[], true);
    let closed = f.socket.disconnect();

    assert_eq!(closed.await, Ok(()));
    assert_eq!(sent.await, Ok(()));
    let data = Message::MatchDataSend(realtime::MatchDataSend {
        match_id: "m1".into(),
        op_code: 1,
        data: b"a".to_vec(),
        presences: vec![],
        reliable: true,
    });
    assert_eq!(f.fake.sent(), [envelope("", data)]);
    let frames = f.fake.sent_frames();
    let close = Frame::Close {
        code: 1000,
        reason: String::new(),
    };
    assert_eq!(frames.len(), 2, "{frames:?}");
    assert_eq!(frames[1], close);
}

#[test]
fn socket_debug_shows_no_token() {
    let f = fixture();
    let session = session();
    futures::executor::block_on(f.socket.connect(&session, true)).unwrap();
    let debug = format!("{:?}", f.socket);
    assert!(!debug.contains(&session.token()), "{debug}");
    assert!(!debug.contains("token"), "{debug}");
    assert!(debug.contains("connected: true"), "{debug}");
}
