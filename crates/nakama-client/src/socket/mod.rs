//! The realtime socket: the [`Socket`] handle, its configuration and events,
//! the wire codec and the connection driver.

mod chat;
pub(crate) mod codec;
mod config;
pub(crate) mod driver;
mod event;
mod heartbeat;
mod matches;
mod party;
mod party_members;
mod social;
mod url;

pub use chat::ChannelType;
pub use config::{
    DEFAULT_CONNECT_TIMEOUT, DEFAULT_EVENT_CAPACITY, DEFAULT_HEARTBEAT_INTERVAL,
    DEFAULT_REQUEST_TIMEOUT, Protocol, SocketConfig,
};
pub use event::{DisconnectInfo, RealtimeEvent, close_code};

use crate::client::{Inner, with_bearer};
use crate::realtime::{self, Envelope, envelope};
use crate::runtime::Runtime;
use crate::transport::{ConnectRequest, FrameSink, FrameStream, SocketTransport};
use crate::{Error, Session};
use driver::{Command, DriverContext};
use std::fmt;
use std::future::Future;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio::sync::{broadcast, mpsc, oneshot};

/// A realtime connection to Nakama, made by
/// [`Client::create_socket`](crate::Client::create_socket).
///
/// Cheap to clone; clones share one connection. Server pushes and connection
/// changes arrive on [`Socket::events`].
///
/// Every method returns a `Send + 'static` future that runs on any executor.
/// The connection itself runs on the client's runtime.
///
/// - A request needs a connected socket. Before [`connect`](Self::connect)
///   finishes, and after the connection ends, it fails at once with
///   [`Error::NotConnected`].
/// - A request with no reply within [`SocketConfig::request_timeout`] fails
///   with [`Error::Timeout`]. [`ping`](Self::ping) is the exception.
/// - A request in flight when the connection ends fails with
///   [`Error::Disconnected`].
///
/// Frames leave in the order the methods are called, not the order the
/// futures are polled. Dropping a returned future does not cancel a send that
/// was already queued.
///
/// Dropping the last clone closes the connection with 1000 (normal closure)
/// and emits [`RealtimeEvent::Disconnected`].
#[derive(Clone)]
pub struct Socket {
    shared: Arc<Shared>,
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Socket>();
};

/// State shared by every clone of a [`Socket`].
struct Shared {
    client: Arc<Inner>,
    runtime: Runtime,
    config: SocketConfig,
    transport: Arc<dyn SocketTransport>,
    events: broadcast::Sender<RealtimeEvent>,
    /// The next request's `cid`. The driver takes heartbeat `cid`s from it too.
    next_cid: Arc<AtomicU64>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    link: Link,
    /// The session and `create_status` of the last connect, for `reconnect`.
    last: Option<(Session, bool)>,
}

/// The socket's connection.
#[derive(Default)]
enum Link {
    /// No connection, and none being opened.
    #[default]
    Idle,
    /// A connect is in progress.
    Connecting,
    /// A driver runs the connection for as long as this channel is open. The
    /// driver closes the channel before it reports the end of the connection.
    /// It is unbounded (ruling R22), so a method queues its command
    /// synchronously, when it is called.
    Open(mpsc::UnboundedSender<Command>),
}

impl Socket {
    pub(crate) fn new(
        client: Arc<Inner>,
        runtime: Runtime,
        config: SocketConfig,
        transport: Arc<dyn SocketTransport>,
    ) -> Socket {
        // `broadcast::channel` panics on a capacity of 0.
        let (events, _) = broadcast::channel(config.event_capacity.max(1));
        let shared = Shared {
            client,
            runtime,
            config,
            transport,
            events,
            next_cid: Arc::new(AtomicU64::new(1)),
            state: Mutex::default(),
        };
        Socket {
            shared: Arc::new(shared),
        }
    }

    /// Connects with `session`. `create_status` makes the user appear online
    /// to their followers.
    ///
    /// With [`ClientConfig::auto_refresh`](crate::ClientConfig::auto_refresh)
    /// on, an expiring session is refreshed first. If the session was not
    /// refreshed then and Nakama refuses the upgrade with a 401 (clock skew,
    /// say), the session is refreshed once and the connect is tried once
    /// more; a second 401 is returned. There is no retry when `auto_refresh`
    /// is off, when the session has no refresh token, or right after the
    /// pre-connect refresh. Every refresh goes through
    /// [`Client::session_refreshed`](crate::Client::session_refreshed).
    ///
    /// When a refresh is needed and the refresh token has expired, the
    /// connect fails with [`Error::SessionExpired`]. When the server rejects
    /// the refresh, as after
    /// [`Client::session_logout`](crate::Client::session_logout), it fails
    /// with the refresh's own error, an [`Error::Api`] with status 401.
    ///
    /// Fails with [`Error::AlreadyConnected`] while the socket is connected
    /// or connecting. On success, [`RealtimeEvent::Connected`] is emitted
    /// before the future resolves.
    ///
    /// The connect runs to completion even if the future is dropped once
    /// polled. A failure to build the default TLS configuration for `wss` is
    /// returned here.
    ///
    /// The session token is only checked at connect. Against Nakama 3.42, a
    /// socket stays open after the token expires: with a 10 s token expiry,
    /// a socket still answered `ping` and RPCs 20 s after connecting. A
    /// [`reconnect`](Self::reconnect) refreshes an expiring session first.
    ///
    /// nakama-cpp: `connect`.
    pub fn connect(
        &self,
        session: &Session,
        create_status: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.start_connect(Some((session.clone(), create_status)))
    }

    /// Connects again with the session and `create_status` of the last
    /// [`connect`](Self::connect), refreshing the session first as `connect`
    /// does, and refreshing and retrying once after a 401 (see
    /// [`connect`](Self::connect)). The session is the caller's handle, so its
    /// current token is used.
    ///
    /// As with `connect`, a refresh token that has expired gives
    /// [`Error::SessionExpired`], and one the server rejects gives the
    /// refresh's [`Error::Api`] with status 401. Retrying does not help
    /// either: the user must sign in again.
    ///
    /// Fails with [`Error::NotConnected`] if `connect` never ran, and with
    /// [`Error::AlreadyConnected`] while the socket is connected or connecting.
    pub fn reconnect(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.start_connect(None)
    }

    /// Closes the connection with 1000 (normal closure). The close frame gets
    /// at most 1 s to go out, and the socket does not wait for the server's
    /// answer. Requests in flight fail with [`Error::Disconnected`], and
    /// [`RealtimeEvent::Disconnected`] is emitted once, before the future
    /// resolves.
    ///
    /// Writes in progress or queued before the disconnect are handled first.
    /// If one of them stalls, as when the server stopped reading, the
    /// connection ends with [`close_code::TRANSPORT_ERROR`] (4001) once that
    /// write has waited [`SocketConfig::request_timeout`], and no close frame
    /// is sent. The future still resolves with `Ok(())` once the connection
    /// has ended.
    ///
    /// Fails with [`Error::NotConnected`] when the socket is not connected,
    /// including while it is connecting.
    ///
    /// nakama-cpp: `disconnect`.
    pub fn disconnect(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let (done, closed) = oneshot::channel();
        let queued = self.shared.submit(|| Command::Disconnect { done });
        async move {
            queued?;
            closed.await.map_err(|_| driver_stopped())
        }
    }

    /// Whether the socket is connected now.
    ///
    /// nakama-cpp: `isConnected`.
    pub fn is_connected(&self) -> bool {
        self.shared.commands().is_ok()
    }

    /// Subscribes to the socket's events. A receiver holds up to
    /// [`SocketConfig::event_capacity`] unread events; one that falls behind
    /// gets `RecvError::Lagged` and then the newest events. The channel
    /// closes once every clone is dropped and the connection has ended.
    pub fn events(&self) -> broadcast::Receiver<RealtimeEvent> {
        self.shared.events.subscribe()
    }

    /// Sends a `ping` and resolves when the matching `pong` arrives. Use it to
    /// check the connection at once, for example when the app returns from
    /// the background.
    ///
    /// The pong must arrive within [`SocketConfig::heartbeat_interval`]. With
    /// the heartbeat off, the ping waits [`SocketConfig::request_timeout`]
    /// for it instead. Without it, the connection is taken for dead: the
    /// socket closes it with [`close_code::HEARTBEAT_FAILURE`] (4000), emits
    /// [`RealtimeEvent::Disconnected`], and this future fails with
    /// [`Error::Disconnected`].
    ///
    /// A stalled write ends the connection instead. If any write stalls
    /// before the pong arrives, the ping's own included, as when the server
    /// stopped reading, the connection ends with
    /// [`close_code::TRANSPORT_ERROR`] (4001) once that write has waited
    /// `request_timeout`. No close frame is sent, and this future fails with
    /// [`Error::Disconnected`].
    ///
    /// nakama-cpp has no public ping; its heartbeat (`NRtClient::heartbeat`)
    /// sends the same message.
    pub fn ping(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let pong = self.request(envelope::Message::Ping(realtime::Ping {}));
        async move { pong.await.map(drop) }
    }

    /// Queues `message` with a fresh `cid` now, and resolves with the envelope
    /// that carries the same `cid`. A reply carrying `Error` is
    /// [`Error::Realtime`].
    pub(crate) fn request(
        &self,
        message: envelope::Message,
    ) -> impl Future<Output = Result<Envelope, Error>> + Send + use<> {
        let (reply, answer) = oneshot::channel();
        let queued = self.shared.submit(|| Command::Request {
            cid: self.shared.next_cid(),
            message,
            reply,
        });
        async move {
            queued?;
            answer.await.unwrap_or_else(|_| Err(driver_stopped()))
        }
    }

    /// Queues `message` with no `cid` now, and resolves once the frame is
    /// written.
    pub(crate) fn send_unacked(
        &self,
        message: envelope::Message,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let (written, done) = oneshot::channel();
        let queued = self.shared.submit(|| Command::Send { message, written });
        async move {
            queued?;
            done.await.unwrap_or_else(|_| Err(driver_stopped()))
        }
    }

    /// Connects with `target`, or with the last session when it is `None`.
    fn start_connect(
        &self,
        target: Option<(Session, bool)>,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let shared = Arc::clone(&self.shared);
        async move {
            let attempt = Attempt::begin(shared, target)?;
            let runtime = attempt.shared.runtime.clone();
            runtime.spawn(attempt.run()).await?
        }
    }
}

impl fmt::Debug for Socket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Socket")
            .field("config", &self.shared.config)
            .field("connected", &self.is_connected())
            .finish_non_exhaustive()
    }
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        // No update can panic halfway, so a poisoned state is still consistent.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The open connection's command channel.
    fn commands(&self) -> Result<mpsc::UnboundedSender<Command>, Error> {
        match &self.state().link {
            Link::Open(commands) if !commands.is_closed() => Ok(commands.clone()),
            _ => Err(Error::NotConnected),
        }
    }

    /// Queues the command `make` builds for the driver, at once. `make` runs
    /// only on a connected socket, so a failed request takes no `cid`. A
    /// closed channel means the connection has just ended. The returned
    /// futures hold no handle to the socket, so they never keep the
    /// connection of a dropped socket open.
    fn submit(&self, make: impl FnOnce() -> Command) -> Result<(), Error> {
        let commands = self.commands()?;
        commands.send(make()).map_err(|_| Error::NotConnected)
    }

    fn next_cid(&self) -> String {
        driver::next_cid(&self.next_cid)
    }
}

/// The driver dropped a command unanswered, which only happens when the
/// client's runtime shuts down.
fn driver_stopped() -> Error {
    Error::Internal("realtime socket driver stopped".into())
}

/// One connect in progress. It holds the socket in `Connecting` and sets it
/// back to `Idle` if it ends without a connection, whether it failed or was
/// cancelled.
struct Attempt {
    shared: Arc<Shared>,
    session: Session,
    create_status: bool,
    opened: bool,
}

impl Attempt {
    /// Claims the socket for a connect with `target`, or with the last
    /// session when it is `None`.
    fn begin(shared: Arc<Shared>, target: Option<(Session, bool)>) -> Result<Attempt, Error> {
        let mut state = shared.state();
        let (session, create_status) = target
            .or_else(|| state.last.clone())
            .ok_or(Error::NotConnected)?;
        match &state.link {
            Link::Connecting => return Err(Error::AlreadyConnected),
            Link::Open(commands) if !commands.is_closed() => return Err(Error::AlreadyConnected),
            _ => {}
        }
        state.link = Link::Connecting;
        state.last = Some((session.clone(), create_status));
        drop(state);
        Ok(Attempt {
            shared,
            session,
            create_status,
            opened: false,
        })
    }

    async fn run(mut self) -> Result<(), Error> {
        let shared = Arc::clone(&self.shared);
        let shared = &shared;
        let create_status = self.create_status;
        // The URL carries the token, so it is rebuilt for each try.
        let conn = with_bearer(
            &shared.client,
            &self.session,
            |_| true,
            |data| async move {
                let config = &shared.config;
                let request = ConnectRequest {
                    url: url::socket_url(
                        &shared.client.config,
                        &data.token,
                        create_status,
                        config.protocol,
                    ),
                    tls: config.tls.clone(),
                    timeout: config.connect_timeout,
                };
                shared.transport.connect(request).await
            },
        )
        .await?;
        self.open(conn);
        Ok(())
    }

    /// Publishes the connection, emits `Connected` and starts the driver.
    fn open(&mut self, conn: (FrameSink, FrameStream)) {
        let shared = &self.shared;
        let (commands, receiver) = mpsc::unbounded_channel();
        let ctx = DriverContext {
            protocol: shared.config.protocol,
            request_timeout: shared.config.request_timeout,
            heartbeat_interval: shared.config.heartbeat_interval,
            next_cid: Arc::clone(&shared.next_cid),
            events: shared.events.clone(),
        };
        shared.state().link = Link::Open(commands);
        self.opened = true;
        // An error only means nobody is subscribed, which is fine.
        let _ = shared.events.send(RealtimeEvent::Connected);
        // The driver holds the runtime until it ends, so the close frame
        // still goes out when the client was dropped before the socket.
        let runtime = shared.runtime.clone();
        let driver = shared.runtime.spawn(async move {
            driver::drive(conn, receiver, ctx).await;
            drop(runtime);
        });
        // Detached: the driver ends with the connection.
        drop(driver);
    }
}

impl Drop for Attempt {
    fn drop(&mut self) {
        if !self.opened {
            self.shared.state().link = Link::Idle;
        }
    }
}

#[cfg(test)]
mod connect_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
