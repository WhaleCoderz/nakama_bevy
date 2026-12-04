//! Reconnecting the realtime socket after it drops.
//!
//! [`Reconnect`] decides when to try. The systems here feed it the socket's
//! messages and run the attempts it asks for. The plugin pings the socket
//! when the app returns from the background, so a connection that died
//! there arrives as [`SocketDisconnected`] like any other drop.
//!
//! It does not retry after a normal closure the app made itself (code 1000
//! from the client's side), and it stops when an attempt fails because the
//! session cannot be refreshed or with `AlreadyConnected`. The session
//! cannot be refreshed when the client sees that the refresh token has
//! expired (`SessionExpired`, found without asking the server), or when the
//! server rejects the refresh (`Api` with status 401).

use crate::flow;
use crate::status::{Status, StatusLog};
use bevy::prelude::*;
use bevy_nakama::nakama_client::socket::close_code;
use bevy_nakama::prelude::*;
use std::time::Duration;

/// How long to wait after a drop, or after a failed attempt, before the next
/// attempt.
pub const RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// When to reconnect. Its logic holds no Bevy types.
///
/// - After a drop it waits [`RETRY_INTERVAL`], then asks for one attempt. A
///   normal closure the app made itself is not a drop.
/// - While that attempt is in flight it asks for no other, so no attempt
///   meets a socket that is already connecting.
/// - A failed attempt starts the wait again, unless [`AfterFailure`] says
///   that retrying stops.
/// - A drop before the first connect, or while it is already reconnecting,
///   changes nothing.
#[derive(Resource, Debug, Default)]
pub struct Reconnect {
    phase: Phase,
}

#[derive(Debug, Default)]
enum Phase {
    /// No connection to keep up: the first connect has not happened yet,
    /// the app closed the socket itself, or the session was rejected. The
    /// next connect is the login flow's job.
    #[default]
    Idle,
    /// The socket is connected.
    Connected,
    /// Waiting to try again, with the time waited so far.
    Waiting(Duration),
    /// An attempt is in flight.
    Attempting,
}

/// What [`Reconnect`] does after a failed attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterFailure {
    /// It waits [`RETRY_INTERVAL`] and tries again.
    Retry,
    /// It stops: the server rejected the session, so the user must sign in
    /// again. The refresh token has expired (`SessionExpired`), or the
    /// server refused the refresh (`Api` with status 401), as after a
    /// logout.
    SignInAgain,
    /// It stops: the socket is already connected or connecting. This is not
    /// a failure.
    AlreadyConnected,
}

impl AfterFailure {
    fn of(error: &Error) -> AfterFailure {
        match error {
            Error::SessionExpired | Error::Api { status: 401, .. } => AfterFailure::SignInAgain,
            Error::AlreadyConnected => AfterFailure::AlreadyConnected,
            _ => AfterFailure::Retry,
        }
    }
}

impl Reconnect {
    /// The socket disconnected, as `info` says.
    pub fn on_disconnected(&mut self, info: &DisconnectInfo) {
        if !matches!(self.phase, Phase::Connected) {
            return;
        }
        self.phase = if is_closed_by_the_app(info) {
            Phase::Idle
        } else {
            Phase::Waiting(Duration::ZERO)
        };
    }

    /// Adds `elapsed` to the wait. Returns `true` when an attempt should
    /// start now; the caller then reports how it ended.
    pub fn tick(&mut self, elapsed: Duration) -> bool {
        let Phase::Waiting(waited) = self.phase else {
            return false;
        };
        let waited = waited + elapsed;
        if waited < RETRY_INTERVAL {
            self.phase = Phase::Waiting(waited);
            return false;
        }
        self.phase = Phase::Attempting;
        true
    }

    /// The attempt in flight failed with `error`. Returns what happens next.
    pub fn on_attempt_failed(&mut self, error: &Error) -> AfterFailure {
        let next = AfterFailure::of(error);
        if matches!(self.phase, Phase::Attempting) {
            self.phase = match next {
                AfterFailure::Retry => Phase::Waiting(Duration::ZERO),
                AfterFailure::SignInAgain => Phase::Idle,
                // The socket is up, so its next drop is retried.
                AfterFailure::AlreadyConnected => Phase::Connected,
            };
        }
        next
    }

    /// The socket connected.
    pub fn on_connected(&mut self) {
        self.phase = Phase::Connected;
    }
}

/// Whether the app closed the socket itself. `disconnect`, and dropping every
/// handle to the socket, close it with 1000 from the client's side.
fn is_closed_by_the_app(info: &DisconnectInfo) -> bool {
    !info.remote && info.code == close_code::NORMAL_CLOSURE
}

/// Adds [`Reconnect`] and the systems that drive it.
pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Reconnect>()
        .add_systems(Update, (track_connection, start_attempt).chain());
}

/// Feeds the socket's connects and drops to [`Reconnect`], and shows each drop.
///
/// Like every reader of socket messages, it runs every frame: a message lasts
/// about two frames.
fn track_connection(
    mut connected: MessageReader<SocketConnected>,
    mut disconnected: MessageReader<SocketDisconnected>,
    mut reconnect: ResMut<Reconnect>,
    mut status: ResMut<StatusLog>,
) {
    // An attempt starts only after a drop read in an earlier frame, so a
    // connect read in this frame came before any drop read with it.
    for _ in connected.read() {
        reconnect.on_connected();
    }
    for SocketDisconnected(info) in disconnected.read() {
        reconnect.on_disconnected(info);
        status.push(Status::disconnected(info));
    }
}

/// Starts an attempt when [`Reconnect`] asks for one.
///
/// `reconnect` uses the session of the first connect, and refreshes it first
/// if it is about to expire.
///
/// The wait is wall-clock time. Virtual time counts at most 250 ms a frame,
/// and an out-of-focus window runs about one frame a second.
fn start_attempt(
    time: Res<Time<Real>>,
    socket: Res<NakamaSocket>,
    mut reconnect: ResMut<Reconnect>,
    mut status: ResMut<StatusLog>,
    mut commands: Commands,
) {
    if reconnect.tick(time.delta()) {
        status.push(Status::Reconnecting);
        commands
            .spawn_nakama_task(socket.reconnect())
            .observe(on_attempt_done);
    }
}

/// Rejoins the room after a successful attempt. After a failed one, it tells
/// [`Reconnect`] and logs what happens next.
///
/// Success is not reported to [`Reconnect`] here: the attempt emitted
/// [`SocketConnected`] before it resolved, and `track_connection` reads it.
fn on_attempt_done(
    done: On<NakamaTaskDone<()>>,
    socket: Res<NakamaSocket>,
    mut reconnect: ResMut<Reconnect>,
    mut commands: Commands,
) {
    match &done.result {
        Ok(()) => flow::rejoin(&mut commands, &socket),
        Err(e) => match reconnect.on_attempt_failed(e) {
            AfterFailure::Retry => warn!("reconnect failed: {e}"),
            AfterFailure::SignInAgain => {
                error!("reconnect stopped: the session was rejected ({e}); sign in again")
            }
            AfterFailure::AlreadyConnected => {
                info!("reconnect stopped: the socket is already connected or connecting")
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::slow_frame_app;

    const MS: Duration = Duration::from_millis(1);

    /// A drop the app did not ask for: the heartbeat failed.
    fn lost() -> DisconnectInfo {
        DisconnectInfo {
            code: close_code::HEARTBEAT_FAILURE,
            reason: "Heartbeat failure".into(),
            remote: false,
        }
    }

    /// A normal closure, made by the client when `remote` is false.
    fn normal_closure(remote: bool) -> DisconnectInfo {
        DisconnectInfo {
            code: close_code::NORMAL_CLOSURE,
            reason: String::new(),
            remote,
        }
    }

    /// A failure worth retrying: the server refused the connection.
    fn refused() -> Error {
        Error::Transport("connection refused".into())
    }

    /// A machine whose connection was up and has just dropped.
    fn dropped() -> Reconnect {
        let mut reconnect = Reconnect::default();
        reconnect.on_connected();
        reconnect.on_disconnected(&lost());
        reconnect
    }

    /// A machine whose first attempt after a drop is in flight.
    fn attempting() -> Reconnect {
        let mut reconnect = dropped();
        assert!(reconnect.tick(RETRY_INTERVAL));
        reconnect
    }

    #[test]
    fn a_disconnect_schedules_one_attempt_after_the_interval() {
        let mut reconnect = dropped();
        assert!(!reconnect.tick(RETRY_INTERVAL - MS));
        assert!(reconnect.tick(MS));
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "an attempt is in flight"
        );
    }

    #[test]
    fn a_failed_attempt_schedules_the_next_one() {
        let mut reconnect = attempting();
        assert_eq!(reconnect.on_attempt_failed(&refused()), AfterFailure::Retry);
        assert!(!reconnect.tick(RETRY_INTERVAL - MS));
        assert!(reconnect.tick(MS));
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "an attempt is in flight"
        );
    }

    #[test]
    fn a_second_disconnect_while_reconnecting_starts_nothing_new() {
        let mut reconnect = dropped();
        assert!(!reconnect.tick(RETRY_INTERVAL - MS));
        reconnect.on_disconnected(&lost());
        assert!(
            reconnect.tick(MS),
            "a disconnect while waiting restarts no wait"
        );
        reconnect.on_disconnected(&lost());
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "a disconnect while an attempt is in flight starts no second one"
        );
    }

    #[test]
    fn a_disconnect_before_the_first_connect_is_ignored() {
        let mut reconnect = Reconnect::default();
        reconnect.on_disconnected(&lost());
        assert!(!reconnect.tick(RETRY_INTERVAL * 3));
    }

    #[test]
    fn a_normal_closure_by_the_app_starts_no_retry() {
        let mut reconnect = Reconnect::default();
        reconnect.on_connected();
        reconnect.on_disconnected(&normal_closure(false));
        assert!(!reconnect.tick(RETRY_INTERVAL * 3));
    }

    #[test]
    fn a_normal_closure_by_the_server_is_retried() {
        let mut reconnect = Reconnect::default();
        reconnect.on_connected();
        reconnect.on_disconnected(&normal_closure(true));
        assert!(reconnect.tick(RETRY_INTERVAL));
    }

    #[test]
    fn a_rejected_session_stops_retrying() {
        let rejected = [
            Error::SessionExpired,
            Error::Api {
                status: 401,
                code: GrpcCode::Unauthenticated,
                message: "refresh rejected".into(),
            },
        ];
        for error in rejected {
            let mut reconnect = attempting();
            assert_eq!(
                reconnect.on_attempt_failed(&error),
                AfterFailure::SignInAgain,
                "{error}"
            );
            assert!(!reconnect.tick(RETRY_INTERVAL * 3), "{error}");

            // After a new sign-in connects the socket, drops are retried.
            reconnect.on_connected();
            reconnect.on_disconnected(&lost());
            assert!(reconnect.tick(RETRY_INTERVAL), "{error}");
        }
    }

    #[test]
    fn already_connected_stops_retrying() {
        let mut reconnect = attempting();
        assert_eq!(
            reconnect.on_attempt_failed(&Error::AlreadyConnected),
            AfterFailure::AlreadyConnected
        );
        assert!(!reconnect.tick(RETRY_INTERVAL * 3));

        // The socket is up, so its next drop is retried.
        reconnect.on_disconnected(&lost());
        assert!(reconnect.tick(RETRY_INTERVAL));
    }

    #[test]
    fn connected_stops_retrying() {
        let mut reconnect = dropped();
        reconnect.on_connected();
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "connected while waiting"
        );

        reconnect.on_disconnected(&lost());
        assert!(reconnect.tick(RETRY_INTERVAL));
        reconnect.on_connected();
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "connected by the attempt"
        );

        reconnect.on_disconnected(&lost());
        assert!(
            reconnect.tick(RETRY_INTERVAL),
            "a later drop is retried again"
        );
    }

    #[test]
    fn the_retry_wait_is_wall_clock_time_when_frames_are_slow() {
        let mut app = slow_frame_app();
        app.insert_resource(dropped())
            .add_systems(Update, start_attempt);
        // Frame deltas: 0 s, then 1 s each, so the wait reaches 2 s on the
        // third frame. Virtual time would count only 250 ms per frame.
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(app.world().resource::<StatusLog>().text(), "reconnecting");
    }
}
