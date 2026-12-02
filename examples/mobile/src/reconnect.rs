//! Reconnecting the realtime socket after it drops.
//!
//! [`Reconnect`] decides when to try. The systems here feed it the socket's
//! messages and run the attempts it asks for. The plugin pings the socket
//! when the app returns from the background, so a connection that died
//! there arrives as [`SocketDisconnected`] like any other drop.

use crate::flow;
use crate::status::{Status, StatusLog};
use bevy::prelude::*;
use bevy_nakama::prelude::*;
use std::time::Duration;

/// How long to wait after a drop, or after a failed attempt, before the next
/// attempt.
pub const RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// When to reconnect. Its logic holds no Bevy types.
///
/// - After a drop it waits [`RETRY_INTERVAL`], then asks for one attempt.
/// - While that attempt is in flight it asks for no other, so no attempt
///   meets a socket that is already connecting.
/// - A failed attempt starts the wait again.
/// - A drop before the first connect, or while it is already reconnecting,
///   changes nothing.
#[derive(Resource, Debug, Default)]
pub struct Reconnect {
    phase: Phase,
}

#[derive(Debug, Default)]
enum Phase {
    /// The first connect has not happened yet. It is the login flow's job.
    #[default]
    NotStarted,
    /// The socket is connected.
    Connected,
    /// Waiting to try again, with the time waited so far.
    Waiting(Duration),
    /// An attempt is in flight.
    Attempting,
}

impl Reconnect {
    /// The socket disconnected.
    pub fn on_disconnected(&mut self) {
        if matches!(self.phase, Phase::Connected) {
            self.phase = Phase::Waiting(Duration::ZERO);
        }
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

    /// The attempt in flight failed.
    pub fn on_attempt_failed(&mut self) {
        if matches!(self.phase, Phase::Attempting) {
            self.phase = Phase::Waiting(Duration::ZERO);
        }
    }

    /// The socket connected.
    pub fn on_connected(&mut self) {
        self.phase = Phase::Connected;
    }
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
        reconnect.on_disconnected();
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

/// Rejoins the room after a successful attempt, or schedules the next one.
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
        Err(e) => {
            warn!("reconnect failed: {e}");
            reconnect.on_attempt_failed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::slow_frame_app;

    const MS: Duration = Duration::from_millis(1);

    /// A machine whose connection was up and has just dropped.
    fn dropped() -> Reconnect {
        let mut reconnect = Reconnect::default();
        reconnect.on_connected();
        reconnect.on_disconnected();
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
        let mut reconnect = dropped();
        assert!(reconnect.tick(RETRY_INTERVAL));
        reconnect.on_attempt_failed();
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
        reconnect.on_disconnected();
        assert!(
            reconnect.tick(MS),
            "a disconnect while waiting restarts no wait"
        );
        reconnect.on_disconnected();
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "a disconnect while an attempt is in flight starts no second one"
        );
    }

    #[test]
    fn a_disconnect_before_the_first_connect_is_ignored() {
        let mut reconnect = Reconnect::default();
        reconnect.on_disconnected();
        assert!(!reconnect.tick(RETRY_INTERVAL * 3));
    }

    #[test]
    fn connected_stops_retrying() {
        let mut reconnect = dropped();
        reconnect.on_connected();
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "connected while waiting"
        );

        reconnect.on_disconnected();
        assert!(reconnect.tick(RETRY_INTERVAL));
        reconnect.on_connected();
        assert!(
            !reconnect.tick(RETRY_INTERVAL * 3),
            "connected by the attempt"
        );

        reconnect.on_disconnected();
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
