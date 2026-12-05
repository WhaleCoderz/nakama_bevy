//! The app's story: log in, connect the socket, join a room and chat in it.

use crate::status::{Status, StatusLog};
use bevy::prelude::*;
use bevy_nakama::nakama_client::{Error, realtime};
use bevy_nakama::prelude::*;
use std::time::Duration;
use uuid::Uuid;

/// The chat room the app joins.
const ROOM: &str = "mobile-example";
/// How often the app writes to the room.
const WRITE_INTERVAL: Duration = Duration::from_secs(3);
/// What the app writes. Chat content must be a JSON object.
const CONTENT: &str = r#"{"text":"hello from the mobile example"}"#;

/// The room's chat: who the user is, where to write, and what came back.
#[derive(Resource, Default)]
struct Chat {
    /// The signed-in user, whose own messages are counted.
    user_id: Option<String>,
    /// The room's channel while the app is in it.
    channel_id: Option<String>,
    /// The time since the last write.
    since_write: Duration,
    /// How many of the user's new messages came back.
    received: u32,
}

/// Adds the login at startup and the chat systems.
pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<Chat>()
        .add_systems(Startup, log_in)
        .add_systems(Update, (leave_on_disconnect, count_messages, write_message));
}

fn log_in(nakama: Res<Nakama>, mut status: ResMut<StatusLog>, mut commands: Commands) {
    status.push(Status::LoggingIn);
    // A new account on each launch keeps test runs apart. A real game stores
    // its device id and reuses it, so the player keeps their account.
    let device_id = Uuid::new_v4().to_string();
    commands
        .spawn_nakama_task(nakama.authenticate_device(&device_id, AuthOptions::default()))
        .observe(on_logged_in);
}

fn on_logged_in(
    done: On<NakamaTaskDone<Session>>,
    socket: Res<NakamaSocket>,
    mut chat: ResMut<Chat>,
    mut status: ResMut<StatusLog>,
    mut commands: Commands,
) {
    let session = match &done.result {
        Ok(session) => session,
        Err(e) => {
            error!("login failed: {e}");
            return;
        }
    };
    let user_id = session.user_id();
    status.push(Status::LoggedIn(user_id.clone()));
    chat.user_id = Some(user_id);
    // `true` shows the user as online to their followers.
    commands
        .spawn_nakama_task(socket.connect(session, true))
        .observe(on_connected);
}

fn on_connected(
    done: On<NakamaTaskDone<()>>,
    socket: Res<NakamaSocket>,
    mut status: ResMut<StatusLog>,
    mut commands: Commands,
) {
    if let Err(e) = &done.result {
        error!("socket connect failed: {e}");
        return;
    }
    status.push(Status::SocketConnected);
    join(&mut commands, &socket).observe(on_joined);
}

/// Joins the room again after a reconnect, and shows `reconnected` once the
/// app is back in it.
pub(crate) fn rejoin(commands: &mut Commands, socket: &NakamaSocket) {
    join(commands, socket).observe(on_rejoined);
}

fn join<'a>(commands: &'a mut Commands, socket: &NakamaSocket) -> EntityCommands<'a> {
    // Not persisted: the example never reads the room's history.
    let join = socket.join_chat(ROOM, ChannelType::Room, Some(false), Some(false));
    commands.spawn_nakama_task(join)
}

fn on_joined(
    done: On<NakamaTaskDone<realtime::Channel>>,
    mut chat: ResMut<Chat>,
    mut status: ResMut<StatusLog>,
) {
    let shown = Status::JoinedRoom(ROOM.to_owned());
    enter_room(&done.result, &mut chat, &mut status, shown);
}

fn on_rejoined(
    done: On<NakamaTaskDone<realtime::Channel>>,
    mut chat: ResMut<Chat>,
    mut status: ResMut<StatusLog>,
) {
    enter_room(&done.result, &mut chat, &mut status, Status::Reconnected);
}

/// Starts writing to the joined room and shows `shown`.
fn enter_room(
    joined: &Result<realtime::Channel, Error>,
    chat: &mut Chat,
    status: &mut StatusLog,
    shown: Status,
) {
    match joined {
        Ok(channel) => {
            chat.channel_id = Some(channel.id.clone());
            chat.since_write = Duration::ZERO;
            status.push(shown);
        }
        Err(e) => error!("joining room {ROOM} failed: {e}"),
    }
}

/// Stops writing while the socket is down. A reconnect rejoins the room.
fn leave_on_disconnect(
    mut disconnected: MessageReader<SocketDisconnected>,
    mut chat: ResMut<Chat>,
) {
    if disconnected.read().count() > 0 {
        chat.channel_id = None;
    }
}

/// Counts the user's own new messages as the server sends them back.
///
/// It runs every frame, because a message lasts about two frames.
fn count_messages(
    mut messages: MessageReader<ChannelMessageReceived>,
    mut chat: ResMut<Chat>,
    mut status: ResMut<StatusLog>,
) {
    let chat = &mut *chat;
    let before = chat.received;
    for ChannelMessageReceived(message) in messages.read() {
        // Code 0 is a new message; 1 and 2 are edits and removals.
        let is_new = message.code.unwrap_or(0) == 0;
        if is_new && chat.user_id.as_deref() == Some(message.sender_id.as_str()) {
            chat.received += 1;
        }
    }
    if chat.received != before {
        status.push(Status::Messages(chat.received));
    }
}

/// Writes to the room every [`WRITE_INTERVAL`] while the app is in it.
///
/// The interval is wall-clock time, as in `reconnect::start_attempt`.
fn write_message(
    time: Res<Time<Real>>,
    socket: Res<NakamaSocket>,
    mut chat: ResMut<Chat>,
    mut commands: Commands,
) {
    let chat = &mut *chat;
    let Some(channel_id) = &chat.channel_id else {
        return;
    };
    chat.since_write += time.delta();
    if chat.since_write < WRITE_INTERVAL {
        return;
    }
    chat.since_write = Duration::ZERO;
    commands
        .spawn_nakama_task(socket.write_chat_message(channel_id, CONTENT))
        .observe(on_written);
}

fn on_written(done: On<NakamaTaskDone<realtime::ChannelMessageAck>>) {
    if let Err(e) = &done.result {
        warn!("chat write failed: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::slow_frame_app;

    #[test]
    fn the_write_interval_is_wall_clock_time_when_frames_are_slow() {
        let mut app = slow_frame_app();
        app.insert_resource(Chat {
            channel_id: Some("2...mobile-example".to_owned()),
            ..default()
        })
        .add_systems(Update, write_message);
        let since_write = |app: &App| app.world().resource::<Chat>().since_write;
        // Frame deltas: 0 s, then 1 s each. Virtual time would count only
        // 250 ms per frame.
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(since_write(&app), Duration::from_secs(2));
        app.update();
        assert_eq!(since_write(&app), Duration::ZERO, "the write started");
    }
}
