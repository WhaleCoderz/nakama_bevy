//! Tests of the connection driver. The heartbeat tests run `drive` in the
//! test's own runtime under a paused clock (ruling R8).

use super::*;
use crate::realtime::{Match, MatchCreate, MatchData, MatchDataSend, Ping, Pong};
use crate::testing::FakeSocketTransport;
use crate::transport::{ConnectRequest, SocketTransport};
use futures_util::{sink, stream};
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::task::JoinHandle;

const INTERVAL: Duration = Duration::from_secs(5);
/// More pongs than any test needs. A heartbeat whose wake time stays in
/// the past would ping forever and keep a paused clock from advancing,
/// so the responder panics instead, and the test fails rather than hangs.
const MAX_PONGS: usize = 1_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

fn context(
    heartbeat_interval: Option<Duration>,
    request_timeout: Duration,
    events: broadcast::Sender<RealtimeEvent>,
) -> DriverContext {
    DriverContext {
        protocol: Protocol::Protobuf,
        request_timeout,
        heartbeat_interval,
        next_cid: Arc::new(AtomicU64::new(1)),
        events,
    }
}

/// A connection whose stream ends at once, with no close frame.
fn ending_connection() -> (FrameSink, FrameStream) {
    let sink = sink::drain().sink_map_err(|never| match never {});
    (Box::pin(sink), Box::pin(stream::empty()))
}

fn heartbeat_failure() -> DisconnectInfo {
    DisconnectInfo {
        code: 4000,
        reason: "Heartbeat failure".into(),
        remote: false,
    }
}

/// Frames that arrived while the driver was not running. Its stream hands
/// them out when polled but never wakes the driver, so the driver sees
/// them only once something else wakes it, together with whatever else
/// became ready meanwhile. That is how the socket and an overdue timer are
/// both ready when an app resumes from the background. Like a real
/// socket, it draws on the task's cooperative budget. Envelopes carry
/// `cid` "1".
#[derive(Clone, Default)]
struct Backlog(Arc<std::sync::Mutex<VecDeque<Frame>>>);

impl Backlog {
    fn push(&self, message: envelope::Message) {
        let envelope = Envelope {
            cid: "1".into(),
            message: Some(message),
        };
        self.push_frame(codec::encode(Protocol::Protobuf, &envelope).unwrap());
    }

    fn push_frame(&self, frame: Frame) {
        self.0.lock().unwrap().push_back(frame);
    }

    fn stream(&self) -> FrameStream {
        let queue = Arc::clone(&self.0);
        Box::pin(stream::poll_fn(move |cx| {
            let coop = std::task::ready!(tokio::task::coop::poll_proceed(cx));
            match queue.lock().unwrap().pop_front() {
                Some(frame) => {
                    coop.made_progress();
                    std::task::Poll::Ready(Some(Ok(frame)))
                }
                // Pending registers no waker, on purpose.
                None => std::task::Poll::Pending,
            }
        }))
    }
}

/// A driver running in the test's own runtime, so a paused clock reaches
/// its timers, over the halves of a fake connection.
struct Harness {
    fake: Arc<FakeSocketTransport>,
    commands: mpsc::UnboundedSender<Command>,
    events: broadcast::Receiver<RealtimeEvent>,
    next_cid: Arc<AtomicU64>,
    driver: JoinHandle<()>,
    start: Instant,
}

impl Harness {
    async fn start(heartbeat_interval: Option<Duration>) -> Harness {
        Harness::launch(heartbeat_interval, REQUEST_TIMEOUT, None).await
    }

    /// Like [`Harness::start`], with its own `request_timeout`.
    async fn start_with_timeout(
        heartbeat_interval: Option<Duration>,
        request_timeout: Duration,
    ) -> Harness {
        Harness::launch(heartbeat_interval, request_timeout, None).await
    }

    /// Like [`Harness::start`], but the driver reads `stream` instead of
    /// the fake's stream. Sent frames are still recorded by the fake.
    async fn start_reading(heartbeat_interval: Option<Duration>, stream: FrameStream) -> Harness {
        Harness::launch(heartbeat_interval, REQUEST_TIMEOUT, Some(stream)).await
    }

    async fn launch(
        heartbeat_interval: Option<Duration>,
        request_timeout: Duration,
        stream: Option<FrameStream>,
    ) -> Harness {
        let fake = FakeSocketTransport::new(Protocol::Protobuf);
        let request = ConnectRequest {
            url: "ws://127.0.0.1:7350/ws".into(),
            tls: None,
            timeout: Duration::from_secs(1),
        };
        let (sink, fake_stream) = fake.connect(request).await.unwrap();
        let conn = (sink, stream.unwrap_or(fake_stream));
        let (events, received) = broadcast::channel(16);
        let (commands, receiver) = mpsc::unbounded_channel();
        let ctx = context(heartbeat_interval, request_timeout, events);
        let next_cid = Arc::clone(&ctx.next_cid);
        let start = Instant::now();
        let driver = tokio::spawn(drive(conn, receiver, ctx));
        Harness {
            fake,
            commands,
            events: received,
            next_cid,
            driver,
            start,
        }
    }

    /// Sleeps until `millis` after the driver started.
    async fn at(&self, millis: u64) {
        tokio::time::sleep_until(self.start + Duration::from_millis(millis)).await;
    }

    /// Answers every ping with a pong of the same cid, up to [`MAX_PONGS`].
    fn answer_pings(&self) {
        let answered = std::sync::atomic::AtomicUsize::new(0);
        self.fake.on_send(move |sent| match sent.message {
            Some(envelope::Message::Ping(_)) => {
                let count = answered.fetch_add(1, Ordering::Relaxed);
                assert!(count < MAX_PONGS, "runaway heartbeat");
                vec![Envelope {
                    cid: sent.cid.clone(),
                    message: Some(envelope::Message::Pong(Pong {})),
                }]
            }
            _ => vec![],
        });
    }

    /// Sends an envelope with no `cid` and waits until it is written.
    async fn send_match_data(&self) {
        assert_eq!(self.queue_match_data().await, Ok(Ok(())));
    }

    /// The fake server pushes a match-data envelope, and the driver reads it.
    async fn push_match_data(&self) {
        let message = envelope::Message::MatchData(MatchData::default());
        self.fake.push(Envelope {
            cid: String::new(),
            message: Some(message),
        });
        tokio::task::yield_now().await;
    }

    /// Queues a send with no `cid` without waiting; the receiver gets the
    /// result of the write.
    fn queue_match_data(&self) -> oneshot::Receiver<Result<(), Error>> {
        let (written, done) = oneshot::channel();
        let message = envelope::Message::MatchDataSend(MatchDataSend::default());
        let command = Command::Send { message, written };
        assert!(self.commands.send(command).is_ok());
        done
    }

    /// Sends a request as `Socket::request` does; the receiver gets its
    /// reply.
    async fn request(
        &self,
        message: envelope::Message,
    ) -> oneshot::Receiver<Result<Envelope, Error>> {
        let (reply, answer) = oneshot::channel();
        let cid = next_cid(&self.next_cid);
        let command = Command::Request {
            cid,
            message,
            reply,
        };
        assert!(self.commands.send(command).is_ok());
        answer
    }

    /// Sends a ping as `Socket::ping` does.
    async fn ping(&self) -> oneshot::Receiver<Result<Envelope, Error>> {
        self.request(envelope::Message::Ping(Ping {})).await
    }

    async fn match_create(&self) -> oneshot::Receiver<Result<Envelope, Error>> {
        let message = envelope::Message::MatchCreate(MatchCreate::default());
        self.request(message).await
    }

    fn pings(&self) -> usize {
        let sent = self.fake.sent();
        let is_ping = |e: &&Envelope| matches!(e.message, Some(envelope::Message::Ping(_)));
        sent.iter().filter(is_ping).count()
    }

    fn closes(&self) -> Vec<Frame> {
        let frames = self.fake.sent_frames().into_iter();
        frames
            .filter(|f| matches!(f, Frame::Close { .. }))
            .collect()
    }

    fn disconnects(&mut self) -> Vec<DisconnectInfo> {
        let mut seen = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            if let RealtimeEvent::Disconnected(info) = event {
                seen.push(info);
            }
        }
        seen
    }

    /// The connection ended with a 4000 close frame and one `Disconnected`.
    fn assert_heartbeat_failure(&mut self) {
        assert!(self.driver.is_finished(), "the driver is still running");
        let close = Frame::Close {
            code: close_code::HEARTBEAT_FAILURE,
            reason: "Heartbeat failure".into(),
        };
        assert_eq!(self.closes(), [close]);
        assert_eq!(self.disconnects(), [heartbeat_failure()]);
    }
}

#[tokio::test(start_paused = true)]
async fn idle_interval_sends_one_ping() {
    let h = Harness::start(Some(INTERVAL)).await;
    h.at(4_999).await;
    assert_eq!(h.pings(), 0);
    h.at(5_001).await;
    assert_eq!(h.pings(), 1);
    assert_eq!(h.fake.sent_frames().len(), 1, "only the ping went out");
}

#[tokio::test(start_paused = true)]
async fn recent_send_postpones_the_ping() {
    let h = Harness::start(Some(INTERVAL)).await;
    h.at(4_000).await;
    h.send_match_data().await;
    h.push_match_data().await;
    h.at(5_001).await;
    assert_eq!(h.pings(), 0);
    h.at(8_999).await;
    assert_eq!(h.pings(), 0);
    h.at(9_001).await;
    assert_eq!(h.pings(), 1);
}

/// Streaming sends without any reply must still ping: a connection that
/// accepts writes but never answers is dead. The last send is at 9 000 ms
/// because the connection fails at 10 000 ms.
#[tokio::test(start_paused = true)]
async fn streaming_sends_without_replies_still_ping() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    for millis in (0..=9_000).step_by(1_000) {
        h.at(millis).await;
        h.send_match_data().await;
    }
    h.at(5_100).await;
    assert_eq!(h.pings(), 1);
    h.at(10_100).await;
    h.assert_heartbeat_failure();
}

#[tokio::test(start_paused = true)]
async fn receiving_without_sending_still_pings() {
    let h = Harness::start(Some(INTERVAL)).await;
    for millis in (1_000..=5_000).step_by(1_000) {
        h.at(millis).await;
        h.push_match_data().await;
    }
    h.at(5_100).await;
    assert_eq!(h.pings(), 1);
}

#[tokio::test(start_paused = true)]
async fn two_way_traffic_without_pings_stays_quiet() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    for millis in (1_000..=20_000).step_by(1_000) {
        h.at(millis).await;
        h.send_match_data().await;
        h.push_match_data().await;
    }
    assert_eq!(h.pings(), 0);
    assert!(h.disconnects().is_empty());
    assert!(!h.driver.is_finished());
}

#[tokio::test(start_paused = true)]
async fn missing_pong_closes_with_4000() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    h.at(9_999).await;
    assert_eq!(h.pings(), 1);
    assert!(!h.driver.is_finished());
    assert!(h.closes().is_empty());
    h.at(10_001).await;
    h.assert_heartbeat_failure();
    assert_eq!(h.pings(), 1, "no second ping while the first is unanswered");
}

/// Ruling R11, as in nakama-cpp: no idle ping while a request awaits its
/// reply. Idleness counts from the last send, so once the request
/// resolves after more than an interval, the ping goes out at once.
#[tokio::test(start_paused = true)]
async fn pending_request_postpones_the_idle_ping() {
    let h = Harness::start(Some(INTERVAL)).await;
    h.answer_pings();
    let answer = h.match_create().await;
    h.at(5_001).await;
    assert_eq!(h.pings(), 0, "a request is pending");
    h.at(7_000).await;
    let reply = Envelope {
        cid: "1".into(),
        message: Some(envelope::Message::Match(Match::default())),
    };
    h.fake.push(reply.clone());
    assert_eq!(answer.await, Ok(Ok(reply)));
    h.at(7_001).await;
    assert_eq!(h.pings(), 1);
    h.at(11_999).await;
    assert_eq!(h.pings(), 1, "the next one waits a full interval");
    assert!(!h.driver.is_finished());
}

/// Ruling R11: a heartbeat ping already sent still fails the connection,
/// even while a later request is pending.
#[tokio::test(start_paused = true)]
async fn pending_request_does_not_postpone_the_pong_deadline() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    h.at(5_001).await;
    assert_eq!(h.pings(), 1);
    h.at(6_000).await;
    let answer = h.match_create().await;
    h.at(9_999).await;
    assert!(!h.driver.is_finished());
    h.at(10_001).await;
    h.assert_heartbeat_failure();
    let expected = Err(Error::Disconnected(heartbeat_failure()));
    assert_eq!(answer.await, Ok(expected));
}

/// Review Important 1: the driver runs late, as after the app was frozen
/// in the background. The pong arrived meanwhile, so when the deadline's
/// timer wakes the driver, the pong and the deadline are both ready. The
/// pong must win.
#[tokio::test(start_paused = true)]
async fn buffered_pong_wins_over_its_overdue_deadline() {
    let backlog = Backlog::default();
    let mut h = Harness::start_reading(Some(INTERVAL), backlog.stream()).await;
    h.at(5_001).await;
    assert_eq!(h.pings(), 1);
    backlog.push(envelope::Message::Pong(Pong {}));
    h.at(10_001).await;
    assert!(!h.driver.is_finished(), "a live connection was closed");
    assert!(h.closes().is_empty());
    assert!(h.disconnects().is_empty());
}

/// The same for a request: a reply that arrived while the driver was not
/// running wins over the timeout that also passed meanwhile.
#[tokio::test(start_paused = true)]
async fn buffered_reply_wins_over_its_overdue_timeout() {
    let backlog = Backlog::default();
    let h = Harness::start_reading(None, backlog.stream()).await;
    let answer = h.match_create().await;
    h.at(1).await;
    backlog.push(envelope::Message::Match(Match::default()));
    h.at(15_001).await;
    let reply = Envelope {
        cid: "1".into(),
        message: Some(envelope::Message::Match(Match::default())),
    };
    assert_eq!(answer.await, Ok(Ok(reply)));
}

/// The pong waits behind more frames than one task poll's budget covers,
/// so the first drain stops early. The deadline must not be decided until
/// the drain has reached the pong.
#[tokio::test(start_paused = true)]
async fn pong_behind_a_budget_of_frames_still_wins() {
    let backlog = Backlog::default();
    let mut h = Harness::start_reading(Some(INTERVAL), backlog.stream()).await;
    h.at(5_001).await;
    for _ in 0..300 {
        backlog.push_frame(Frame::Binary(vec![0xff]));
    }
    backlog.push(envelope::Message::Pong(Pong {}));
    h.at(10_001).await;
    assert!(!h.driver.is_finished(), "a live connection was closed");
    assert!(h.disconnects().is_empty());
}

#[tokio::test(start_paused = true)]
async fn pong_keeps_connection_alive() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    h.answer_pings();
    h.at(60_001).await;
    assert_eq!(h.pings(), 12, "one ping per idle interval");
    assert!(!h.driver.is_finished());
    assert!(h.closes().is_empty());
    assert!(h.disconnects().is_empty());
}

#[tokio::test(start_paused = true)]
async fn heartbeat_none_never_pings() {
    let h = Harness::start(None).await;
    h.at(60_000).await;
    assert!(h.fake.sent_frames().is_empty());
    assert!(!h.driver.is_finished());
}

/// A zero interval would ping at once and give each pong no time at all,
/// so it turns the heartbeat off, as `None` does. An explicit ping then
/// waits the request timeout.
#[tokio::test(start_paused = true)]
async fn zero_heartbeat_interval_turns_the_heartbeat_off() {
    let mut h = Harness::start(Some(Duration::ZERO)).await;
    h.at(60_000).await;
    assert!(h.fake.sent_frames().is_empty());
    assert!(!h.driver.is_finished());
    let answer = h.ping().await;
    h.at(60_000 + 14_999).await;
    assert!(!h.driver.is_finished());
    h.at(60_000 + 15_001).await;
    h.assert_heartbeat_failure();
    let expected = Err(Error::Disconnected(heartbeat_failure()));
    assert_eq!(answer.await, Ok(expected));
}

/// Ruling R6: the ping's future fails with the disconnect, not a timeout.
#[tokio::test(start_paused = true)]
async fn explicit_ping_without_pong_closes_with_4000() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    h.at(1_000).await;
    let answer = h.ping().await;
    h.at(5_999).await;
    assert!(!h.driver.is_finished());
    assert_eq!(h.pings(), 1, "the heartbeat waits on the explicit ping");
    h.at(6_001).await;
    h.assert_heartbeat_failure();
    let expected = Err(Error::Disconnected(heartbeat_failure()));
    assert_eq!(answer.await, Ok(expected));
}

#[tokio::test(start_paused = true)]
async fn explicit_ping_without_heartbeat_waits_the_request_timeout() {
    let mut h = Harness::start(None).await;
    let answer = h.ping().await;
    h.at(14_999).await;
    assert!(!h.driver.is_finished());
    h.at(15_001).await;
    h.assert_heartbeat_failure();
    let expected = Err(Error::Disconnected(heartbeat_failure()));
    assert_eq!(answer.await, Ok(expected));
}

#[tokio::test(start_paused = true)]
async fn explicit_ping_answered_resolves_and_keeps_the_heartbeat() {
    let mut h = Harness::start(Some(INTERVAL)).await;
    h.answer_pings();
    let answer = h.ping().await;
    assert!(matches!(answer.await, Ok(Ok(reply)) if reply.cid == "1"));
    h.at(5_001).await;
    assert_eq!(
        h.pings(),
        2,
        "the idle clock restarted at the explicit ping"
    );
    assert!(!h.driver.is_finished());
    assert!(h.disconnects().is_empty());
}

/// QA Important 1: the transport has queued its reply to the server's close
/// frame, and only closing the write half writes it. The driver must close
/// it, and send no close frame of its own.
#[tokio::test]
async fn server_close_closes_the_write_half_and_sends_no_close() {
    let mut h = Harness::start(None).await;
    h.fake.close_from_server(1000, "bye");
    let ended = tokio::time::timeout(Duration::from_secs(5), &mut h.driver).await;
    assert!(matches!(ended, Ok(Ok(()))), "the driver did not end");
    assert_eq!(h.fake.sink_closes(), 1);
    assert!(h.closes().is_empty(), "the transport sends the reply");
    let info = DisconnectInfo {
        code: 1000,
        reason: "bye".into(),
        remote: true,
    };
    assert_eq!(h.disconnects(), [info]);
}

/// A write half that takes frames but never finishes closing, as when the
/// peer stopped reading.
struct StuckSink;

impl futures_util::Sink<Frame> for StuckSink {
    type Error = Error;

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn start_send(self: Pin<&mut Self>, _: Frame) -> Result<(), Error> {
        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Pending
    }
}

/// A peer that cannot take the close reply delays `Disconnected` and the
/// failing of pending requests by [`CLOSE_ACK_TIMEOUT`], and no more.
#[tokio::test(start_paused = true)]
async fn stuck_close_reply_delays_the_end_by_the_bound_only() {
    let (events, mut received) = broadcast::channel(4);
    let ctx = context(None, REQUEST_TIMEOUT, events);
    let (commands, receiver) = mpsc::unbounded_channel();
    let (reply, answer) = oneshot::channel();
    let message = envelope::Message::MatchCreate(MatchCreate::default());
    let request = Command::Request {
        cid: "1".into(),
        message,
        reply,
    };
    assert!(commands.send(request).is_ok());
    let close = Frame::Close {
        code: 1000,
        reason: "bye".into(),
    };
    let conn: (FrameSink, FrameStream) = (Box::pin(StuckSink), Box::pin(stream::iter([Ok(close)])));

    let started = Instant::now();
    let ended = tokio::time::timeout(Duration::from_secs(60), drive(conn, receiver, ctx)).await;
    let elapsed = started.elapsed();

    assert!(ended.is_ok(), "the driver stalled");
    let bound = CLOSE_ACK_TIMEOUT..CLOSE_ACK_TIMEOUT + Duration::from_millis(10);
    assert!(bound.contains(&elapsed), "{elapsed:?}");
    let info = DisconnectInfo {
        code: 1000,
        reason: "bye".into(),
        remote: true,
    };
    assert_eq!(answer.await, Ok(Err(Error::Disconnected(info.clone()))));
    assert!(matches!(received.try_recv(), Ok(RealtimeEvent::Disconnected(got)) if got == info));
    assert!(received.try_recv().is_err(), "Disconnected only once");
}

#[tokio::test]
async fn stream_end_without_close_frame_is_a_transport_error() {
    let (events, mut received) = broadcast::channel(4);
    let ctx = context(None, REQUEST_TIMEOUT, events);
    let (commands, receiver) = mpsc::unbounded_channel();
    let (reply, answer) = oneshot::channel();
    let message = envelope::Message::MatchCreate(MatchCreate::default());
    let request = Command::Request {
        cid: "1".into(),
        message,
        reply,
    };
    assert!(commands.send(request).is_ok());

    drive(ending_connection(), receiver, ctx).await;
    let info = DisconnectInfo {
        code: close_code::TRANSPORT_ERROR,
        reason: "connection closed without a close frame".into(),
        remote: false,
    };
    assert!(commands.is_closed());
    assert_eq!(answer.await, Ok(Err(Error::Disconnected(info.clone()))));
    assert!(matches!(
        received.try_recv(),
        Ok(RealtimeEvent::Disconnected(got)) if got == info
    ));
}

/// The command channel is unbounded (ruling R22): a push either fails at
/// once or is counted before the driver closes the channel, and the final
/// drain answers every counted command. So every command pushed from another
/// thread while the driver ends is answered with the disconnect, and none is
/// dropped unanswered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn command_pushed_while_the_driver_ends_is_rejected_not_lost() {
    let (events, _) = broadcast::channel(4);
    let ctx = context(None, REQUEST_TIMEOUT, events);
    let (commands, receiver) = mpsc::unbounded_channel();
    let (first, first_pushed) = std::sync::mpsc::channel();
    let pusher = std::thread::spawn(move || {
        let mut answers = Vec::new();
        loop {
            let (reply, answer) = oneshot::channel();
            let request = Command::Request {
                cid: answers.len().to_string(),
                message: envelope::Message::MatchCreate(MatchCreate::default()),
                reply,
            };
            if commands.send(request).is_err() {
                return answers;
            }
            answers.push(answer);
            if answers.len() == 1 {
                let _ = first.send(());
            }
        }
    });
    first_pushed.recv().unwrap();
    let wait = Duration::from_secs(5);
    let ended = tokio::time::timeout(wait, drive(ending_connection(), receiver, ctx)).await;
    assert!(ended.is_ok(), "the driver stalled");

    let answers = pusher.join().unwrap();
    let info = DisconnectInfo {
        code: close_code::TRANSPORT_ERROR,
        reason: "connection closed without a close frame".into(),
        remote: false,
    };
    assert!(!answers.is_empty());
    for answer in answers {
        assert_eq!(answer.await, Ok(Err(Error::Disconnected(info.clone()))));
    }
}

const STALL_TIMEOUT: Duration = Duration::from_secs(2);

fn write_timeout() -> DisconnectInfo {
    DisconnectInfo {
        code: close_code::TRANSPORT_ERROR,
        reason: WRITE_TIMEOUT_REASON.into(),
        remote: false,
    }
}

/// A write that never completes ends the connection at `request_timeout`
/// with 4001, tells the sender, and attempts no close frame on the stalled
/// sink.
#[tokio::test(start_paused = true)]
async fn stalled_write_ends_the_connection_with_a_transport_error() {
    let mut h = Harness::start_with_timeout(None, STALL_TIMEOUT).await;
    h.fake.stall_writes();
    let written = h.queue_match_data();
    h.at(1_999).await;
    assert!(h.disconnects().is_empty());
    h.at(2_001).await;
    assert_eq!(h.disconnects(), [write_timeout()]);
    assert_eq!(written.await, Ok(Err(Error::Disconnected(write_timeout()))));
    assert!(h.fake.sent_frames().is_empty());
}

/// With nothing in flight, the close frame gives up after 1 s.
#[tokio::test(start_paused = true)]
async fn disconnect_with_a_stalled_writer_still_finishes() {
    let h = Harness::start_with_timeout(None, STALL_TIMEOUT).await;
    h.fake.stall_writes();
    let (done, mut finished) = oneshot::channel();
    assert!(h.commands.send(Command::Disconnect { done }).is_ok());
    h.at(999).await;
    assert!(finished.try_recv().is_err(), "finished before the bound");
    h.at(1_001).await;
    assert_eq!(finished.try_recv(), Ok(()));
}

/// A `Disconnect` queued behind a stalled write: the write times out at 2 s,
/// the queue is rejected, and the connection ends with 4001, not 1000.
#[tokio::test(start_paused = true)]
async fn disconnect_queued_behind_a_stalled_write_finishes_with_4001() {
    let mut h = Harness::start_with_timeout(None, STALL_TIMEOUT).await;
    h.fake.stall_writes();
    let _written = h.queue_match_data();
    let (done, mut finished) = oneshot::channel();
    assert!(h.commands.send(Command::Disconnect { done }).is_ok());
    h.at(2_001).await;
    assert_eq!(finished.try_recv(), Ok(()));
    assert_eq!(h.disconnects(), [write_timeout()]);
}

#[tokio::test(start_paused = true)]
async fn stalled_write_fails_pending_requests_with_disconnected() {
    let mut h = Harness::start_with_timeout(None, STALL_TIMEOUT).await;
    let pending = h.match_create().await;
    h.at(100).await;
    h.fake.stall_writes();
    let written = h.queue_match_data();
    h.at(2_101).await;
    assert_eq!(h.disconnects(), [write_timeout()]);
    assert_eq!(pending.await, Ok(Err(Error::Disconnected(write_timeout()))));
    assert_eq!(written.await, Ok(Err(Error::Disconnected(write_timeout()))));
}
