//! The realtime socket: the [`Socket`] handle, its configuration and events,
//! the wire codec and the connection driver.

pub(crate) mod codec;
mod config;
pub(crate) mod driver;
mod event;
mod heartbeat;
mod matches;
mod social;
mod url;

pub use config::{
    DEFAULT_CONNECT_TIMEOUT, DEFAULT_EVENT_CAPACITY, DEFAULT_HEARTBEAT_INTERVAL,
    DEFAULT_REQUEST_TIMEOUT, Protocol, SocketConfig,
};
pub use event::{DisconnectInfo, RealtimeEvent, close_code};

use crate::client::{Inner, ensure_session_fresh};
use crate::realtime::{self, Envelope, envelope};
use crate::runtime::Runtime;
use crate::transport::{ConnectRequest, FrameSink, FrameStream, SocketTransport};
use crate::{Error, Session};
use driver::{Command, DriverContext};
use std::fmt;
use std::future::Future;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use tokio::sync::{broadcast, mpsc, oneshot};

/// Commands a connection queues before senders wait for the driver.
const COMMAND_CAPACITY: usize = 64;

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
    Open(mpsc::Sender<Command>),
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
    /// on, an expiring session is refreshed first. Fails with
    /// [`Error::AlreadyConnected`] while the socket is connected or
    /// connecting. On success, [`RealtimeEvent::Connected`] is emitted before
    /// the future resolves.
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
    /// does. The session is the caller's handle, so its current token is used.
    ///
    /// Fails with [`Error::NotConnected`] if `connect` never ran, and with
    /// [`Error::AlreadyConnected`] while the socket is connected or connecting.
    pub fn reconnect(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.start_connect(None)
    }

    /// Closes the connection with 1000 (normal closure). Requests in flight
    /// fail with [`Error::Disconnected`], and
    /// [`RealtimeEvent::Disconnected`] is emitted once, before the future
    /// resolves.
    ///
    /// Fails with [`Error::NotConnected`] when the socket is not connected,
    /// including while it is connecting.
    ///
    /// nakama-cpp: `disconnect`.
    pub fn disconnect(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let shared = Arc::downgrade(&self.shared);
        async move {
            let commands = connection(&shared)?;
            let (done, closed) = oneshot::channel();
            submit(commands, Command::Disconnect { done }).await?;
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
    /// The pong must arrive within [`SocketConfig::heartbeat_interval`], or
    /// within [`SocketConfig::request_timeout`] when the heartbeat is off.
    /// Without it, the connection is taken for dead: the socket closes it
    /// with [`close_code::HEARTBEAT_FAILURE`] (4000), emits
    /// [`RealtimeEvent::Disconnected`], and this future fails with
    /// [`Error::Disconnected`].
    ///
    /// nakama-cpp has no public ping; its heartbeat (`NRtClient::heartbeat`)
    /// sends the same message.
    pub fn ping(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let pong = self.request(envelope::Message::Ping(realtime::Ping {}));
        async move { pong.await.map(drop) }
    }

    /// Sends `message` with a fresh `cid` and resolves with the envelope that
    /// carries the same `cid`. A reply carrying `Error` is [`Error::Realtime`].
    pub(crate) fn request(
        &self,
        message: envelope::Message,
    ) -> impl Future<Output = Result<Envelope, Error>> + Send + use<> {
        let shared = Arc::downgrade(&self.shared);
        async move {
            let (commands, cid) = start_request(&shared)?;
            let (reply, answer) = oneshot::channel();
            submit(
                commands,
                Command::Request {
                    cid,
                    message,
                    reply,
                },
            )
            .await?;
            answer.await.unwrap_or_else(|_| Err(driver_stopped()))
        }
    }

    /// Sends `message` with no `cid` and resolves once the frame is written.
    pub(crate) fn send_unacked(
        &self,
        message: envelope::Message,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let shared = Arc::downgrade(&self.shared);
        async move {
            let commands = connection(&shared)?;
            let (written, done) = oneshot::channel();
            submit(commands, Command::Send { message, written }).await?;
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
    fn commands(&self) -> Result<mpsc::Sender<Command>, Error> {
        match &self.state().link {
            Link::Open(commands) if !commands.is_closed() => Ok(commands.clone()),
            _ => Err(Error::NotConnected),
        }
    }

    fn next_cid(&self) -> String {
        driver::next_cid(&self.next_cid)
    }
}

/// The command channel of a socket that may already be dropped. Futures that
/// use a connection hold the socket weakly, so they never keep the connection
/// of a dropped socket open.
fn connection(shared: &Weak<Shared>) -> Result<mpsc::Sender<Command>, Error> {
    shared.upgrade().ok_or(Error::NotConnected)?.commands()
}

/// Like [`connection`], with a fresh `cid` for a request.
fn start_request(shared: &Weak<Shared>) -> Result<(mpsc::Sender<Command>, String), Error> {
    let shared = shared.upgrade().ok_or(Error::NotConnected)?;
    Ok((shared.commands()?, shared.next_cid()))
}

/// Queues `command` for the driver. A closed channel means the connection
/// has just ended.
async fn submit(commands: mpsc::Sender<Command>, command: Command) -> Result<(), Error> {
    commands
        .send(command)
        .await
        .map_err(|_| Error::NotConnected)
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
        ensure_session_fresh(&self.shared.client, &self.session).await?;
        let config = &self.shared.config;
        let request = ConnectRequest {
            url: url::socket_url(
                &self.shared.client.config,
                &self.session.token(),
                self.create_status,
                config.protocol,
            ),
            tls: config.tls.clone(),
            timeout: config.connect_timeout,
        };
        let conn = self.shared.transport.connect(request).await?;
        self.open(conn);
        Ok(())
    }

    /// Publishes the connection, emits `Connected` and starts the driver.
    fn open(&mut self, conn: (FrameSink, FrameStream)) {
        let shared = &self.shared;
        let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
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
mod test_support;
#[cfg(test)]
mod tests;
