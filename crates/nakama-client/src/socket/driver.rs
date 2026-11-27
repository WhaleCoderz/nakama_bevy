//! The connection driver: one task per open connection. It writes what the
//! socket handles ask for, routes replies by `cid`, broadcasts server pushes,
//! times requests out, and fails everything still pending when the
//! connection ends.

use super::{DisconnectInfo, Protocol, RealtimeEvent, close_code, codec};
use crate::Error;
use crate::realtime::{Envelope, envelope};
use crate::transport::{Frame, FrameSink, FrameStream};
use futures_util::{SinkExt, StreamExt};
use std::collections::{HashMap, VecDeque};
use std::ops::ControlFlow;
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
    pub(crate) events: broadcast::Sender<RealtimeEvent>,
}

/// Runs one connection until the server closes it, it fails, the socket
/// disconnects or every command sender is dropped.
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
        ctx,
        pending: HashMap::new(),
        deadlines: VecDeque::new(),
        on_closed: None,
    };
    let info = loop {
        let deadline = driver.deadlines.front().map(|(at, _)| *at);
        let flow = tokio::select! {
            frame = stream.next() => driver.on_frame(frame),
            command = driver.commands.recv() => driver.on_command(command).await,
            () = sleep_until(deadline) => driver.expire(),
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
    /// already answered are skipped when they expire.
    deadlines: VecDeque<(Instant, String)>,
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
                self.close().await
            }
            // Every `Socket` clone is gone.
            None => self.close().await,
        }
    }

    async fn send_request(
        &mut self,
        cid: String,
        message: envelope::Message,
        reply: Reply,
    ) -> ControlFlow<DisconnectInfo> {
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
        let deadline = Instant::now() + self.ctx.request_timeout;
        self.deadlines.push_back((deadline, cid));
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
            Ok(()) => ControlFlow::Continue(()),
            Err(error) => ControlFlow::Break(transport_error(&error)),
        }
    }

    /// Sends a normal-closure frame and ends the connection.
    async fn close(&mut self) -> ControlFlow<DisconnectInfo> {
        let frame = Frame::Close {
            code: close_code::NORMAL_CLOSURE,
            reason: String::new(),
        };
        // The connection ends either way; a failed write changes nothing.
        let _ = self.sink.send(frame).await;
        ControlFlow::Break(DisconnectInfo {
            code: close_code::NORMAL_CLOSURE,
            reason: String::new(),
            remote: false,
        })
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
    use crate::realtime::MatchCreate;
    use futures_util::{sink, stream};

    /// A connection whose stream ends at once, with no close frame.
    fn ending_connection() -> (FrameSink, FrameStream) {
        let sink = sink::drain().sink_map_err(|never| match never {});
        (Box::pin(sink), Box::pin(stream::empty()))
    }

    #[tokio::test]
    async fn stream_end_without_close_frame_is_a_transport_error() {
        let (events, mut received) = broadcast::channel(4);
        let ctx = DriverContext {
            protocol: Protocol::Protobuf,
            request_timeout: Duration::from_secs(5),
            events,
        };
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
        let ctx = DriverContext {
            protocol: Protocol::Protobuf,
            request_timeout: Duration::from_secs(5),
            events,
        };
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
