//! Two players chat in one room, read the history back, then exit.
//!
//! Needs a Nakama server on `127.0.0.1:7350` (see `tests/server` in the repo)
//! and runs headless: `cargo run -p bevy_nakama --example realtime_chat`.
//!
//! Player one is the Bevy app: it signs in, connects [`NakamaSocket`] and
//! joins a room whose name is unique to the run. Player two is a plain core
//! `Socket` on its own task, started once player one is in the room. Player
//! one writes after it sees player two join; player two waits for that
//! message. Each then lists the room's history and checks it holds the
//! message id, and disconnects.
//!
//! The reader systems (`on_player_two_joined`, `fail_on_socket_error`) run
//! every frame on purpose. Socket events reach the app as messages, and Bevy
//! drops a message after two frames, so a system that only ran now and then
//! would miss them.
//!
//! Player two subscribes to its events before it joins, so it cannot miss
//! the message. History is compared by message id, not content, because the
//! server normalises stored JSON.

use bevy::app::ScheduleRunnerPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy_nakama::nakama_client::{Client, Error, RealtimeEvent, Socket, realtime};
use bevy_nakama::prelude::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast::error::RecvError;

const PLAYER_ONE_DEVICE: &str = "bevy-nakama-example-chat-one";
const PLAYER_TWO_DEVICE: &str = "bevy-nakama-example-chat-two";
const CONTENT: &str = r#"{"text":"hello"}"#;
const HISTORY_LIMIT: i32 = 10;
const FRAME_TIME: Duration = Duration::from_millis(16);
const TIMEOUT_SECS: f32 = 30.0;

#[derive(Resource)]
struct PlayerOne(Session);

/// The room name. It has no `/`, which history listing cannot take in a
/// channel id.
#[derive(Resource)]
struct Room(String);

#[derive(Resource, Default)]
struct Progress {
    one_done: bool,
    two_done: bool,
}

fn main() -> AppExit {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    App::new()
        .add_plugins((
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(FRAME_TIME)),
            LogPlugin::default(),
            NakamaPlugin::new(ClientConfig::default()),
        ))
        .insert_resource(Room(format!("example-chat-{millis}")))
        .init_resource::<Progress>()
        .add_systems(Startup, login)
        .add_systems(
            Update,
            (
                on_player_two_joined,
                fail_on_socket_error,
                finish_when_both_done,
                fail_on_timeout,
            ),
        )
        .run()
}

fn fail(exit: &mut MessageWriter<AppExit>, what: &str, error: &Error) {
    error!("{what}: {error}");
    exit.write(AppExit::error());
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
    room: Res<Room>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(()) => {
            let join = socket.join_chat(&room.0, ChannelType::Room, Some(true), Some(false));
            commands.spawn_nakama_task(join).observe(on_room_joined);
        }
        Err(e) => fail(&mut exit, "socket connect failed", e),
    }
}

fn on_room_joined(
    done: On<NakamaTaskDone<realtime::Channel>>,
    nakama: Res<Nakama>,
    room: Res<Room>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(channel) => {
            info!("player one joined channel {}", channel.id);
            let player_two = run_player_two(Client::clone(&nakama), room.0.clone());
            commands
                .spawn_nakama_task(player_two)
                .observe(on_player_two_done);
        }
        Err(e) => fail(&mut exit, "join_chat failed", e),
    }
}

/// Checks that `channel_id`'s newest messages hold `message_id`.
async fn expect_in_history(
    client: &Client,
    session: &Session,
    channel_id: &str,
    message_id: &str,
) -> Result<(), Error> {
    let list = client
        .list_channel_messages(session, channel_id, Some(HISTORY_LIMIT), Some(false), None)
        .await?;
    if list.messages.iter().any(|m| m.message_id == message_id) {
        return Ok(());
    }
    Err(Error::Internal(format!(
        "history of {channel_id} lacks message {message_id}"
    )))
}

/// Player two: a second device on its own socket, in the same room.
async fn run_player_two(client: Client, room: String) -> Result<(), Error> {
    let session = client
        .authenticate_device(PLAYER_TWO_DEVICE, AuthOptions::default())
        .await?;
    let socket = client.create_socket(SocketConfig::default());
    // Subscribe before joining so no message sent after the join is missed.
    let mut events = socket.events();
    socket.connect(&session, false).await?;
    let channel = socket
        .join_chat(&room, ChannelType::Room, Some(true), Some(false))
        .await?;
    let message_id = loop {
        match events.recv().await {
            Ok(RealtimeEvent::ChannelMessage(m)) if m.content == CONTENT => break m.message_id,
            Ok(_) | Err(RecvError::Lagged(_)) => {}
            Err(RecvError::Closed) => {
                return Err(Error::Internal("socket events closed".to_owned()));
            }
        }
    };
    info!("player two received message {message_id}");
    expect_in_history(&client, &session, &channel.id, &message_id).await?;
    socket.disconnect().await
}

/// Player one, once player two is in: writes, reads the history, disconnects.
async fn run_player_one(
    client: Client,
    socket: Socket,
    session: Session,
    channel_id: String,
) -> Result<(), Error> {
    let ack = socket.write_chat_message(&channel_id, CONTENT).await?;
    info!("player one wrote message {}", ack.message_id);
    expect_in_history(&client, &session, &channel_id, &ack.message_id).await?;
    socket.disconnect().await
}

fn on_player_two_done(
    done: On<NakamaTaskDone<()>>,
    mut progress: ResMut<Progress>,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(()) => {
            info!("player two read the history and disconnected");
            progress.two_done = true;
        }
        Err(e) => fail(&mut exit, "player two failed", e),
    }
}

fn on_player_one_done(
    done: On<NakamaTaskDone<()>>,
    mut progress: ResMut<Progress>,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(()) => {
            info!("player one read the history and disconnected");
            progress.one_done = true;
        }
        Err(e) => fail(&mut exit, "player one failed", e),
    }
}

/// Starts player one's write once a presence other than its own joins.
fn on_player_two_joined(
    mut presences: MessageReader<ChannelPresenceChanged>,
    player: Option<Res<PlayerOne>>,
    nakama: Res<Nakama>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
    mut started: Local<bool>,
) {
    let Some(player) = player else {
        return;
    };
    let me = player.0.user_id();
    let joined = presences
        .read()
        .find(|p| p.0.joins.iter().any(|j| j.user_id != me));
    if let Some(p) = joined
        && !*started
    {
        *started = true;
        let task = run_player_one(
            Client::clone(&nakama),
            socket.0.clone(),
            player.0.clone(),
            p.0.channel_id.clone(),
        );
        commands.spawn_nakama_task(task).observe(on_player_one_done);
    }
}

fn fail_on_socket_error(mut errors: MessageReader<SocketError>, mut exit: MessageWriter<AppExit>) {
    if let Some(e) = errors.read().next() {
        error!("socket error: {}", e.0.message);
        exit.write(AppExit::error());
    }
}

fn finish_when_both_done(progress: Res<Progress>, mut exit: MessageWriter<AppExit>) {
    if progress.one_done && progress.two_done {
        exit.write(AppExit::Success);
    }
}

fn fail_on_timeout(time: Res<Time>, mut exit: MessageWriter<AppExit>) {
    if time.elapsed_secs() >= TIMEOUT_SECS {
        error!("timed out after {TIMEOUT_SECS} s");
        exit.write(AppExit::error());
    }
}
