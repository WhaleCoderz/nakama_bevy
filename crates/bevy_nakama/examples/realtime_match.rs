//! Two players exchange match data through a relayed Nakama match, then exit.
//!
//! Needs a Nakama server on `127.0.0.1:7350` (see `tests/server` in the repo)
//! and runs headless: `cargo run -p bevy_nakama --example realtime_match`.
//!
//! Player one is the Bevy app: it signs in, connects [`NakamaSocket`] and
//! creates the match. Player two is a plain core `Socket` on its own task,
//! started once the match exists. Each player sends `hello` (op 1) and waits
//! for the other's.
//!
//! The reader systems (`on_player_two_joined`, `read_match_data`,
//! `fail_on_socket_error`) run every frame on purpose. Socket events reach the
//! app as messages, and Bevy drops a message after two frames, so a system
//! that only ran now and then would miss it.
//!
//! Player one sends only after it sees player two's join presence, and player
//! two subscribes to its events before it joins, so neither side can miss a
//! message.

use bevy::app::ScheduleRunnerPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy_nakama::nakama_client::{Client, Error, RealtimeEvent, realtime};
use bevy_nakama::prelude::*;
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

const PLAYER_ONE_DEVICE: &str = "bevy-nakama-example-match-one";
const PLAYER_TWO_DEVICE: &str = "bevy-nakama-example-match-two";
const OP_HELLO: i64 = 1;
const HELLO: &[u8] = b"hello";
const FRAME_TIME: Duration = Duration::from_millis(16);
const TIMEOUT_SECS: f32 = 30.0;

#[derive(Resource)]
struct PlayerOne(Session);

#[derive(Resource)]
struct MatchId(String);

#[derive(Resource, Default)]
struct Progress {
    one_received: bool,
    two_done: bool,
}

fn main() -> AppExit {
    App::new()
        .add_plugins((
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(FRAME_TIME)),
            LogPlugin::default(),
            NakamaPlugin::new(ClientConfig::default()),
        ))
        .init_resource::<Progress>()
        .add_systems(Startup, login)
        .add_systems(
            Update,
            (
                on_player_two_joined,
                read_match_data,
                fail_on_socket_error,
                finish_when_both_received,
                fail_on_timeout,
            ),
        )
        .run()
}

fn fail(exit: &mut MessageWriter<AppExit>, what: &str, error: &Error) {
    error!("{what}: {error}");
    exit.write(AppExit::error());
}

fn exit_on_error<T: Send + Sync + 'static>(
    done: On<NakamaTaskDone<T>>,
    mut exit: MessageWriter<AppExit>,
) {
    if let Err(e) = &done.result {
        fail(&mut exit, "request failed", e);
    }
}

fn login(mut commands: Commands, nakama: Res<Nakama>) {
    commands
        .spawn_nakama_task(nakama.authenticate_device(PLAYER_ONE_DEVICE, AuthOptions::default()))
        .observe(on_logged_in);
}

fn on_logged_in(
    done: On<NakamaTaskDone<Session>>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(session) => {
            commands.insert_resource(PlayerOne(session.clone()));
            commands
                .spawn_nakama_task(socket.connect(session, false))
                .observe(on_connected);
        }
        Err(e) => fail(&mut exit, "login failed", e),
    }
}

fn on_connected(
    done: On<NakamaTaskDone<()>>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(()) => {
            commands
                .spawn_nakama_task(socket.create_match(""))
                .observe(on_match_created);
        }
        Err(e) => fail(&mut exit, "socket connect failed", e),
    }
}

fn on_match_created(
    done: On<NakamaTaskDone<realtime::Match>>,
    nakama: Res<Nakama>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(created) => {
            info!("player one created match {}", created.match_id);
            commands.insert_resource(MatchId(created.match_id.clone()));
            let player_two = run_player_two(Client::clone(&nakama), created.match_id.clone());
            commands
                .spawn_nakama_task(player_two)
                .observe(on_player_two_done);
        }
        Err(e) => fail(&mut exit, "create_match failed", e),
    }
}

/// Player two: a second device on its own socket, joined to `match_id`.
async fn run_player_two(client: Client, match_id: String) -> Result<(), Error> {
    let session = client
        .authenticate_device(PLAYER_TWO_DEVICE, AuthOptions::default())
        .await?;
    let socket = client.create_socket(SocketConfig::default());
    // Subscribe before joining so no message sent after the join is missed.
    let mut events = socket.events();
    socket.connect(&session, false).await?;
    socket.join_match(&match_id, HashMap::new()).await?;
    socket
        .send_match_data(&match_id, OP_HELLO, HELLO, &[], true)
        .await?;
    loop {
        match events.recv().await {
            Ok(RealtimeEvent::MatchData(m)) if m.op_code == OP_HELLO && m.data == HELLO => {
                return socket.disconnect().await;
            }
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => {
                return Err(Error::Internal("socket events closed".to_owned()));
            }
        }
    }
}

fn on_player_two_done(
    done: On<NakamaTaskDone<()>>,
    mut progress: ResMut<Progress>,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(()) => {
            info!("player two received hello");
            progress.two_done = true;
        }
        Err(e) => fail(&mut exit, "player two failed", e),
    }
}

/// Sends player one's hello once a presence other than its own joins.
fn on_player_two_joined(
    mut presences: MessageReader<MatchPresenceChanged>,
    player: Option<Res<PlayerOne>>,
    match_id: Option<Res<MatchId>>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
    mut sent: Local<bool>,
) {
    let (Some(player), Some(match_id)) = (player, match_id) else {
        return;
    };
    let me = player.0.user_id();
    let joined = presences
        .read()
        .any(|p| p.0.joins.iter().any(|j| j.user_id != me));
    if joined && !*sent {
        *sent = true;
        commands
            .spawn_nakama_task(socket.send_match_data(&match_id.0, OP_HELLO, HELLO, &[], true))
            .observe(exit_on_error::<()>);
    }
}

fn read_match_data(mut data: MessageReader<MatchDataReceived>, mut progress: ResMut<Progress>) {
    for m in data.read() {
        if m.0.op_code == OP_HELLO && m.0.data == HELLO {
            info!("player one received hello");
            progress.one_received = true;
        }
    }
}

fn fail_on_socket_error(mut errors: MessageReader<SocketError>, mut exit: MessageWriter<AppExit>) {
    if let Some(e) = errors.read().next() {
        error!("socket error: {}", e.0.message);
        exit.write(AppExit::error());
    }
}

/// Once both sides got their hello, player one disconnects and the app exits
/// when the close finishes, so the close frame never races process exit.
fn finish_when_both_received(
    progress: Res<Progress>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
    mut started: Local<bool>,
) {
    if progress.one_received && progress.two_done && !*started {
        *started = true;
        commands
            .spawn_nakama_task(socket.disconnect())
            .observe(on_disconnected);
    }
}

fn on_disconnected(done: On<NakamaTaskDone<()>>, mut exit: MessageWriter<AppExit>) {
    match &done.result {
        Ok(()) => {
            exit.write(AppExit::Success);
        }
        Err(e) => fail(&mut exit, "disconnect failed", e),
    }
}

fn fail_on_timeout(time: Res<Time>, mut exit: MessageWriter<AppExit>) {
    if time.elapsed_secs() >= TIMEOUT_SECS {
        error!("timed out after {TIMEOUT_SECS} s");
        exit.write(AppExit::error());
    }
}
