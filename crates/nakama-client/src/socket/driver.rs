//! The connection driver: one task per open connection. It writes what the
//! socket handles ask for, routes replies by `cid`, broadcasts server pushes,
//! times requests out, runs the heartbeat, and fails everything still pending
//! when the connection ends.

use super::heartbeat::{self, Heartbeat};
use super::{DisconnectInfo, Protocol, RealtimeEvent, close_code, codec};
use crate::Error;
use crate::realtime::{self, Envelope, envelope};
use crate::transport::{Frame, FrameSink, FrameStream};
use futures_util::{SinkExt, StreamExt};
use std::collections::{HashMap, VecDeque};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::Instant;

/// Where the reply to one request goes.
type Reply = oneshot::Sender<Result<Envelope, Error>>;

/// What a socket handle asks the driver to do.
pub(crate) enum Command {
    /// Sends `message` under `cid`; `reply` gets the envelope that answers it.
    Request {
        cid: String,
        message: envelope::Message,
        reply: Reply,
    },
    /// Sends `message` with no `cid`; `written` resolves once it is written.
    Send {
        message: envelope::Message,
        written: oneshot::Sender<Result<(), Error>>,
    },
    /// Closes the connection with 1000; `done` resolves once it is closed.
    Disconnect { done: oneshot::Sender<()> },
}

/// What the driver needs besides the connection and its command channel.
pub(crate) struct DriverContext {
    pub(crate) protocol: Protocol,
    pub(crate) request_timeout: Duration,
    /// Idle time before a heartbeat ping, and how long any ping waits for
    /// its pong; `None` turns the heartbeat off.
    pub(crate) heartbeat_interval: Option<Duration>,
    /// The socket's `cid` counter, shared so that a heartbeat ping never
    /// takes the `cid` of a request.
    pub(crate) next_cid: Arc<AtomicU64>,
    pub(crate) events: broadcast::Sender<RealtimeEvent>,
}

/// Takes the next `cid` from `counter`.
pub(crate) fn next_cid(counter: &AtomicU64) -> String {
    counter.fetch_add(1, Ordering::Relaxed).to_string()
}

/// Runs one connection until the server closes it, it fails, the socket
/// disconnects, every command sender is dropped or a ping goes unanswered.
///
/// When it ends, it closes `commands` first, so the socket reports itself
/// disconnected before anyone hears about it. Then it emits
/// [`RealtimeEvent::Disconnected`] once, fails every pending request and
/// queued send with [`Error::Disconnected`], and last tells a waiting
/// `disconnect` that it is done.
pub(crate) async fn drive(
    conn: (FrameSink, FrameStream),
    commands: mpsc::Receiver<Command>,
    ctx: DriverContext,
) {
    let (sink, mut stream) = conn;
    let mut driver = Driver {
        sink,
        commands,
        heartbeat: Heartbeat::new(ctx.heartbeat_interval, ctx.request_timeout),
        ctx,
        pending: HashMap::new(),
        deadlines: VecDeque::new(),
        on_closed: None,
    };
    let info = loop {
        let deadline = driver.deadlines.front().map(|(at, _)| *at);
        let beat = driver.heartbeat.next_wake(!driver.pending.is_empty());
        let flow = tokio::select! {
            frame = stream.next() => driver.on_frame(frame),
            command = driver.commands.recv() => driver.on_command(command).await,
            () = sleep_until(deadline) => driver.expire(),
            () = sleep_until(beat) => driver.on_heartbeat().await,
        };
        if let ControlFlow::Break(info) = flow {
            break info;
        }
    };
    drop(stream);
    driver.finish(info).await;
}

struct Driver {
    sink: FrameSink,
    commands: mpsc::Receiver<Command>,
    ctx: DriverContext,
    pending: HashMap<String, Reply>,
    /// Request deadlines in sending order. Every request gets the same
    /// timeout, so this is also deadline order. Entries whose request was
    /// already answered are skipped when they expire. Pings are not here:
    /// their deadlines are the heartbeat's.
    deadlines: VecDeque<(Instant, String)>,
    heartbeat: Heartbeat,
    /// Told once the connection is closed, after a `Disconnect` command.
    on_closed: Option<oneshot::Sender<()>>,
}

impl Driver {
    fn on_frame(&mut self, frame: Option<Result<Frame, Error>>) -> ControlFlow<DisconnectInfo> {
        match frame {
            Some(Ok(Frame::Close { code, reason })) => ControlFlow::Break(DisconnectInfo {
                code,
                reason,
                remote: true,
            }),
            Some(Ok(frame)) => {
                self.receive(&frame);
                ControlFlow::Continue(())
            }
            Some(Err(error)) => ControlFlow::Break(transport_error(&error)),
            None => ControlFlow::Break(DisconnectInfo {
                code: close_code::TRANSPORT_ERROR,
                reason: "connection closed without a close frame".into(),
                remote: false,
            }),
        }
    }

    fn receive(&mut self, frame: &Frame) {
        match codec::decode(self.ctx.protocol, frame) {
            Ok(envelope) => self.dispatch(envelope),
            // The error text can quote the payload, so only the shape is logged.
            Err(_) => {
                let (kind, len) = shape(frame);
                tracing::warn!(kind, len, "realtime: skipping a frame that does not decode");
            }
        }
    }

    /// A `cid` makes an envelope a reply, whatever its message; an empty
    /// message is an acknowledgement. Without a `cid` it is a server push.
    fn dispatch(&mut self, envelope: Envelope) {
        if envelope.cid.is_empty() {
            match envelope.message.and_then(RealtimeEvent::from_push) {
                Some(event) => self.emit(event),
                None => {
                    tracing::warn!("realtime: skipping a server message the socket does not handle")
                }
            }
            return;
        }
        self.heartbeat.answered(&envelope.cid);
        match self.pending.remove(&envelope.cid) {
            Some(reply) => {
                // The requester may have given up; nothing else wants the reply.
                let _ = reply.send(into_reply(envelope));
            }
            None => {
                tracing::debug!(cid = %envelope.cid, "realtime: ignoring a reply to no pending request")
            }
        }
    }

    fn emit(&self, event: RealtimeEvent) {
        // An error only means nobody is subscribed, which is fine.
        let _ = self.ctx.events.send(event);
    }

    async fn on_command(&mut self, command: Option<Command>) -> ControlFlow<DisconnectInfo> {
        match command {
            Some(Command::Request {
                cid,
                message,
                reply,
            }) => self.send_request(cid, message, reply).await,
            Some(Command::Send { message, written }) => self.send_unacked(message, written).await,
            Some(Command::Disconnect { done }) => {
                self.on_closed = Some(done);
                self.close(normal_closure()).await
            }
            // Every `Socket` clone is gone.
            None => self.close(normal_closure()).await,
        }
    }

    async fn send_request(
        &mut self,
        cid: String,
        message: envelope::Message,
        reply: Reply,
    ) -> ControlFlow<DisconnectInfo> {
        let is_ping = matches!(message, envelope::Message::Ping(_));
        let envelope = Envelope {
            cid: cid.clone(),
            message: Some(message),
        };
        let frame = match codec::encode(self.ctx.protocol, &envelope) {
            Ok(frame) => frame,
            Err(error) => {
                let _ = reply.send(Err(error));
                return ControlFlow::Continue(());
            }
        };
        self.pending.insert(cid.clone(), reply);
        if is_ping {
            // A missing pong fails the connection, not only the request.
            self.heartbeat.ping_sent(cid);
        } else {
            let deadline = Instant::now() + self.ctx.request_timeout;
            self.deadlines.push_back((deadline, cid));
        }
        self.write(frame).await
    }

    async fn send_unacked(
        &mut self,
        message: envelope::Message,
        written: oneshot::Sender<Result<(), Error>>,
    ) -> ControlFlow<DisconnectInfo> {
        let envelope = Envelope {
            cid: String::new(),
            message: Some(message),
        };
        let frame = match codec::encode(self.ctx.protocol, &envelope) {
            Ok(frame) => frame,
            Err(error) => {
                let _ = written.send(Err(error));
                return ControlFlow::Continue(());
            }
        };
        let flow = self.write(frame).await;
        let result = match &flow {
            ControlFlow::Continue(()) => Ok(()),
            ControlFlow::Break(info) => Err(Error::Disconnected(info.clone())),
        };
        let _ = written.send(result);
        flow
    }

    async fn write(&mut self, frame: Frame) -> ControlFlow<DisconnectInfo> {
        match self.sink.send(frame).await {
            Ok(()) => {
                self.heartbeat.sent();
                ControlFlow::Continue(())
            }
            Err(error) => ControlFlow::Break(transport_error(&error)),
        }
    }

    /// The heartbeat's timer fired. With a ping awaiting its pong, the pong
    /// is overdue and the connection is taken for dead. Otherwise nothing
    /// was sent for a full interval, so a ping goes out.
    async fn on_heartbeat(&mut self) -> ControlFlow<DisconnectInfo> {
        if self.heartbeat.is_awaiting_pong() {
            let failure =
                closed_by_client(close_code::HEARTBEAT_FAILURE, heartbeat::FAILURE_REASON);
            return self.close(failure).await;
        }
        // Nobody waits for this reply; its pong only stops the failure clock.
        let (reply, _) = oneshot::channel();
        let cid = next_cid(&self.ctx.next_cid);
        let ping = envelope::Message::Ping(realtime::Ping {});
        self.send_request(cid, ping, reply).await
    }

    /// Sends a close frame with `info`'s code and reason, and ends the
    /// connection with `info`.
    async fn close(&mut self, info: DisconnectInfo) -> ControlFlow<DisconnectInfo> {
        let frame = Frame::Close {
            code: info.code,
            reason: info.reason.clone(),
        };
        // The connection ends either way; a failed write changes nothing.
        let _ = self.sink.send(frame).await;
        ControlFlow::Break(info)
    }

    /// Fails every request whose deadline has passed with `Error::Timeout`.
    fn expire(&mut self) -> ControlFlow<DisconnectInfo> {
        let now = Instant::now();
        while let Some((_, cid)) = self.deadlines.pop_front_if(|(at, _)| *at <= now) {
            if let Some(reply) = self.pending.remove(&cid) {
                let _ = reply.send(Err(Error::Timeout));
            }
        }
        ControlFlow::Continue(())
    }

    async fn finish(self, info: DisconnectInfo) {
        let Driver {
            sink,
            mut commands,
            ctx,
            pending,
            on_closed,
            ..
        } = self;
        drop(sink);
        commands.close();
        let _ = ctx.events.send(RealtimeEvent::Disconnected(info.clone()));
        for reply in pending.into_values() {
            let _ = reply.send(Err(Error::Disconnected(info.clone())));
        }
        // `recv`, not `try_recv`: after `close`, it waits for senders that
        // hold a permit to push their command, and only then returns `None`.
        // Permits are held only inside `Sender::send`, so this cannot stall.
        while let Some(command) = commands.recv().await {
            reject(command, &info);
        }
        if let Some(done) = on_closed {
            let _ = done.send(());
        }
    }
}

/// Answers a command that arrived after the connection ended.
fn reject(command: Command, info: &DisconnectInfo) {
    match command {
        Command::Request { reply, .. } => {
            let _ = reply.send(Err(Error::Disconnected(info.clone())));
        }
        Command::Send { written, .. } => {
            let _ = written.send(Err(Error::Disconnected(info.clone())));
        }
        // The connection is closed, which is what was asked.
        Command::Disconnect { done } => {
            let _ = done.send(());
        }
    }
}

/// A reply carrying a realtime `Error` fails its request.
fn into_reply(envelope: Envelope) -> Result<Envelope, Error> {
    match envelope.message {
        Some(envelope::Message::Error(error)) => Err(error.into()),
        _ => Ok(envelope),
    }
}

fn normal_closure() -> DisconnectInfo {
    closed_by_client(close_code::NORMAL_CLOSURE, "")
}

fn closed_by_client(code: u16, reason: &str) -> DisconnectInfo {
    DisconnectInfo {
        code,
        reason: reason.into(),
        remote: false,
    }
}

fn transport_error(error: &Error) -> DisconnectInfo {
    DisconnectInfo {
        code: close_code::TRANSPORT_ERROR,
        reason: error.to_string(),
        remote: false,
    }
}

/// The kind and length of a frame, which is all a log line may say about it.
fn shape(frame: &Frame) -> (&'static str, usize) {
    match frame {
        Frame::Text(text) => ("text", text.len()),
        Frame::Binary(bytes) => ("binary", bytes.len()),
        Frame::Close { reason, .. } => ("close", reason.len()),
    }
}

/// Sleeps until `deadline`, or forever without one.
async fn sleep_until(deadline: Option<Instant>) {
    match deadline {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::realtime::{Match, MatchCreate, MatchDataSend, Ping, Pong};
    use crate::testing::FakeSocketTransport;
    use crate::transport::{ConnectRequest, SocketTransport};
    use futures_util::{sink, stream};
    use tokio::task::JoinHandle;

    const INTERVAL: Duration = Duration::from_secs(5);
    /// More pongs than any test needs. A heartbeat whose wake time stays in
    /// the past would ping forever and keep a paused clock from advancing,
    /// so the responder panics instead, and the test fails rather than hangs.
    const MAX_PONGS: usize = 1_000;
    const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

    fn context(
        heartbeat_interval: Option<Duration>,
        events: broadcast::Sender<RealtimeEvent>,
    ) -> DriverContext {
        DriverContext {
            protocol: Protocol::Protobuf,
            request_timeout: REQUEST_TIMEOUT,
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

    /// A driver running in the test's own runtime, so a paused clock reaches
    /// its timers, over the halves of a fake connection.
    struct Harness {
        fake: Arc<FakeSocketTransport>,
        commands: mpsc::Sender<Command>,
        events: broadcast::Receiver<RealtimeEvent>,
        next_cid: Arc<AtomicU64>,
        driver: JoinHandle<()>,
        start: Instant,
    }

    impl Harness {
        async fn start(heartbeat_interval: Option<Duration>) -> Harness {
            let fake = FakeSocketTransport::new(Protocol::Protobuf);
            let request = ConnectRequest {
                url: "ws://127.0.0.1:7350/ws".into(),
                tls: None,
                timeout: Duration::from_secs(1),
            };
            let conn = fake.connect(request).await.unwrap();
            let (events, received) = broadcast::channel(16);
            let (commands, receiver) = mpsc::channel(8);
            let ctx = context(heartbeat_interval, events);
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
            let (written, done) = oneshot::channel();
            let message = envelope::Message::MatchDataSend(MatchDataSend::default());
            let command = Command::Send { message, written };
            assert!(self.commands.send(command).await.is_ok());
            assert_eq!(done.await, Ok(Ok(())));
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
            assert!(self.commands.send(command).await.is_ok());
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
        h.at(5_001).await;
        assert_eq!(h.pings(), 0);
        h.at(8_999).await;
        assert_eq!(h.pings(), 0);
        h.at(9_001).await;
        assert_eq!(h.pings(), 1);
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

    #[tokio::test]
    async fn stream_end_without_close_frame_is_a_transport_error() {
        let (events, mut received) = broadcast::channel(4);
        let ctx = context(None, events);
        let (commands, receiver) = mpsc::channel(1);
        let (reply, answer) = oneshot::channel();
        let message = envelope::Message::MatchCreate(MatchCreate::default());
        let request = Command::Request {
            cid: "1".into(),
            message,
            reply,
        };
        assert!(commands.send(request).await.is_ok());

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

    /// `Sender::send` reserves a permit, then pushes. A command pushed through
    /// a permit taken before the driver closed the channel must still be
    /// answered, not stranded in the closed channel.
    #[tokio::test]
    async fn command_sent_through_a_permit_held_across_the_end_is_rejected() {
        let (events, _) = broadcast::channel(4);
        let ctx = context(None, events);
        let (commands, receiver) = mpsc::channel(1);
        let permit = commands.reserve().await.unwrap();
        let driver = tokio::spawn(drive(ending_connection(), receiver, ctx));
        let wait = Duration::from_secs(5);
        let closed = async {
            while !commands.is_closed() {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(wait, closed).await.unwrap();

        let (reply, answer) = oneshot::channel();
        permit.send(Command::Request {
            cid: "1".into(),
            message: envelope::Message::MatchCreate(MatchCreate::default()),
            reply,
        });
        let info = DisconnectInfo {
            code: close_code::TRANSPORT_ERROR,
            reason: "connection closed without a close frame".into(),
            remote: false,
        };
        let answer = tokio::time::timeout(wait, answer).await;
        assert_eq!(answer, Ok(Ok(Err(Error::Disconnected(info)))));
        assert!(tokio::time::timeout(wait, driver).await.is_ok());
    }
}
