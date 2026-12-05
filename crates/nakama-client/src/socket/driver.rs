//! The connection driver: one task per open connection. It writes what the
//! socket handles ask for, routes replies by `cid`, broadcasts server pushes,
//! times requests out, runs the heartbeat, and fails everything still pending
//! when the connection ends.

use super::heartbeat::{self, Heartbeat};
use super::{DisconnectInfo, Protocol, RealtimeEvent, close_code, codec};
use crate::Error;
use crate::realtime::{self, Envelope, envelope};
use crate::transport::{Frame, FrameSink, FrameStream};
use futures_util::{FutureExt, SinkExt, StreamExt};
use std::collections::{HashMap, VecDeque};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc, oneshot};
use tokio::time::Instant;

/// Where the reply to one request goes.
type Reply = oneshot::Sender<Result<Envelope, Error>>;

/// How long a close frame the client writes may take to go out: its own,
/// when it closes the connection, and its reply to the server's close frame.
/// A peer that stopped reading must not hold up the end of the connection.
/// The driver never waits for the server's answer to its own close frame.
const CLOSE_ACK_TIMEOUT: Duration = Duration::from_secs(1);

/// The reason of the disconnect when a frame write runs out of time.
pub(super) const WRITE_TIMEOUT_REASON: &str = "socket write timed out";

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
/// When it ends after the server's close frame, it first sends the reply
/// close frame, for at most [`CLOSE_ACK_TIMEOUT`]. Then it closes `commands`,
/// so the socket reports itself disconnected before anyone hears about it.
/// Then it emits
/// [`RealtimeEvent::Disconnected`] once, fails every pending request and
/// queued send with [`Error::Disconnected`], and last tells a waiting
/// `disconnect` that it is done.
pub(crate) async fn drive(
    conn: (FrameSink, FrameStream),
    commands: mpsc::UnboundedReceiver<Command>,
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
            () = sleep_until(deadline) => driver.expire(&mut stream),
            () = sleep_until(beat) => driver.on_heartbeat(&mut stream).await,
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
    commands: mpsc::UnboundedReceiver<Command>,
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
        if matches!(frame, Some(Ok(_))) {
            self.heartbeat.received();
        }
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
            let deadline = heartbeat::after(Instant::now(), self.ctx.request_timeout);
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
        // A peer that stopped reading stalls the write; the request timeout
        // bounds it, and the stalled sink gets no close frame.
        match tokio::time::timeout(self.ctx.request_timeout, self.sink.send(frame)).await {
            Ok(Ok(())) => {
                self.heartbeat.sent();
                ControlFlow::Continue(())
            }
            Ok(Err(error)) => ControlFlow::Break(transport_error(&error)),
            Err(_) => ControlFlow::Break(DisconnectInfo {
                code: close_code::TRANSPORT_ERROR,
                reason: WRITE_TIMEOUT_REASON.into(),
                remote: false,
            }),
        }
    }

    /// The heartbeat's timer fired. With a ping awaiting its pong, the pong
    /// is overdue, unless it arrived while the driver was not running; if it
    /// did not, the connection is taken for dead. Otherwise a ping is due: a
    /// full interval has passed since the older of the last send and the
    /// last receive, and no request is pending (a pending request holds the
    /// ping). So a ping goes out.
    async fn on_heartbeat(&mut self, stream: &mut FrameStream) -> ControlFlow<DisconnectInfo> {
        if self.heartbeat.is_awaiting_pong() {
            if self.drain(stream)? && self.heartbeat.is_pong_overdue() {
                let failure =
                    closed_by_client(close_code::HEARTBEAT_FAILURE, heartbeat::FAILURE_REASON);
                return self.close(failure).await;
            }
            return ControlFlow::Continue(());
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
        // The connection ends either way; a failed or late write changes
        // nothing.
        let _ = tokio::time::timeout(CLOSE_ACK_TIMEOUT, self.sink.send(frame)).await;
        ControlFlow::Break(info)
    }

    /// Fails every request whose deadline has passed with `Error::Timeout`,
    /// once the replies that already arrived are handled.
    fn expire(&mut self, stream: &mut FrameStream) -> ControlFlow<DisconnectInfo> {
        if !self.drain(stream)? {
            return ControlFlow::Continue(());
        }
        let now = Instant::now();
        while let Some((_, cid)) = self.deadlines.pop_front_if(|(at, _)| *at <= now) {
            if let Some(reply) = self.pending.remove(&cid) {
                let _ = reply.send(Err(Error::Timeout));
            }
        }
        ControlFlow::Continue(())
    }

    /// Handles every frame that has already arrived. A timer fires late when
    /// the driver did not run for a while, as after the app was frozen in the
    /// background, and what arrived meanwhile must count before the timer
    /// decides; `select!` alone picks its ready branches in random order.
    ///
    /// `Continue(false)` means the task's cooperative budget ran out first,
    /// so frames may still wait and the caller must not decide yet. The loop
    /// comes back to it once the task has yielded.
    fn drain(&mut self, stream: &mut FrameStream) -> ControlFlow<DisconnectInfo, bool> {
        while let Some(frame) = stream.next().now_or_never() {
            self.on_frame(frame)?;
        }
        ControlFlow::Continue(tokio::task::coop::has_budget_remaining())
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
        release(sink, &info).await;
        commands.close();
        let _ = ctx.events.send(RealtimeEvent::Disconnected(info.clone()));
        for reply in pending.into_values() {
            let _ = reply.send(Err(Error::Disconnected(info.clone())));
        }
        // `recv`, not `try_recv`: after `close`, a push either fails at once
        // or was counted before the close. `recv` returns every counted
        // command, waiting for one still being pushed, and only then `None`.
        // A push is one synchronous call, so this cannot stall.
        while let Some(command) = commands.recv().await {
            reject(command, &info);
        }
        if let Some(done) = on_closed {
            let _ = done.send(());
        }
    }
}

/// Lets go of the write half. After the server's close frame, the transport
/// has queued the reply, and only a flush or close writes it, so the half is
/// closed first, within [`CLOSE_ACK_TIMEOUT`]. On every other path the half
/// is dropped unflushed. Either the driver already wrote its own close frame,
/// or the read half failed. On a protocol error or a too-long payload,
/// tokio-websockets queues a close frame of its own (1002, 1007 for invalid
/// UTF-8, or 1009), and that frame is dropped unsent.
async fn release(mut sink: FrameSink, info: &DisconnectInfo) {
    if info.remote {
        // The connection is over either way; a failed or late close changes nothing.
        let _ = tokio::time::timeout(CLOSE_ACK_TIMEOUT, sink.close()).await;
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
#[path = "driver_tests.rs"]
mod tests;
