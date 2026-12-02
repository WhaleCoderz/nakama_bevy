//! The status lines the app shows on screen and logs.

use bevy::prelude::*;
use bevy_nakama::prelude::DisconnectInfo;
use std::collections::VecDeque;
use std::fmt;

/// How many lines the screen keeps. Older lines scroll away.
pub const MAX_LINES: usize = 12;

/// The size of the status text, in logical pixels.
const FONT_SIZE: f32 = 22.0;
/// The space around the text, which keeps it clear of a phone's notch and
/// status bar.
const MARGIN: f32 = 48.0;

/// One step of the app's story. `Display` gives the line that is shown and
/// logged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Device authentication started.
    LoggingIn,
    /// Signed in, with the user id.
    LoggedIn(String),
    /// The realtime socket connected for the first time.
    SocketConnected,
    /// The app joined the chat room with this name.
    JoinedRoom(String),
    /// How many of the user's own chat messages came back.
    Messages(u32),
    /// The socket dropped, with the reason.
    Disconnected(String),
    /// A reconnect attempt started.
    Reconnecting,
    /// The socket is back and the room is rejoined.
    Reconnected,
}

impl Status {
    /// The [`Status::Disconnected`] line for `info`, with its reason and
    /// close code.
    pub fn disconnected(info: &DisconnectInfo) -> Status {
        let reason = if info.reason.is_empty() {
            format!("code {}", info.code)
        } else {
            format!("{} (code {})", info.reason, info.code)
        };
        Status::Disconnected(reason)
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Status::LoggingIn => f.write_str("logging in"),
            Status::LoggedIn(user_id) => write!(f, "logged in as {user_id}"),
            Status::SocketConnected => f.write_str("socket connected"),
            Status::JoinedRoom(name) => write!(f, "joined room {name}"),
            Status::Messages(count) => write!(f, "messages: {count}"),
            Status::Disconnected(reason) => write!(f, "disconnected: {reason}"),
            Status::Reconnecting => f.write_str("reconnecting"),
            Status::Reconnected => f.write_str("reconnected"),
        }
    }
}

/// The lines on screen, newest last.
///
/// Every line is also logged with `info!`, so the log (`adb logcat` on
/// Android) tells the same story as the screen.
#[derive(Resource, Debug, Default)]
pub struct StatusLog {
    lines: VecDeque<Status>,
}

impl StatusLog {
    /// Logs `status` and shows its line.
    ///
    /// A message count replaces the count shown just before it, so the
    /// counter does not push the rest of the story off the screen.
    pub fn push(&mut self, status: Status) {
        info!("{status}");
        let is_count = |s: &Status| matches!(s, Status::Messages(_));
        if is_count(&status) && self.lines.back().is_some_and(is_count) {
            self.lines.pop_back();
        }
        self.lines.push_back(status);
        if self.lines.len() > MAX_LINES {
            self.lines.pop_front();
        }
    }

    /// The lines, one per row.
    pub fn text(&self) -> String {
        let lines: Vec<String> = self.lines.iter().map(Status::to_string).collect();
        lines.join("\n")
    }
}

/// Marks the text that shows the [`StatusLog`].
#[derive(Component)]
struct StatusText;

/// Adds the [`StatusLog`] and the text that shows it.
pub(crate) fn plugin(app: &mut App) {
    app.init_resource::<StatusLog>()
        .add_systems(Startup, spawn_status_text)
        .add_systems(Update, show_status);
}

fn spawn_status_text(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn((
        StatusText,
        Text::default(),
        TextFont {
            font_size: FontSize::Px(FONT_SIZE),
            ..default()
        },
        Node {
            margin: UiRect::all(px(MARGIN)),
            ..default()
        },
    ));
}

/// Copies the log into the text when it changed. A line pushed after this
/// system ran shows on the next frame.
fn show_status(log: Res<StatusLog>, mut text: Single<&mut Text, With<StatusText>>) {
    if log.is_changed() {
        text.0 = log.text();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_nakama::prelude::DisconnectInfo;

    #[test]
    fn status_lines_match_the_spec() {
        let lines = [
            (Status::LoggingIn, "logging in"),
            (Status::LoggedIn("u1".into()), "logged in as u1"),
            (Status::SocketConnected, "socket connected"),
            (Status::JoinedRoom("lobby".into()), "joined room lobby"),
            (Status::Messages(3), "messages: 3"),
            (Status::Disconnected("x".into()), "disconnected: x"),
            (Status::Reconnecting, "reconnecting"),
            (Status::Reconnected, "reconnected"),
        ];
        for (status, line) in lines {
            assert_eq!(status.to_string(), line);
        }
    }

    #[test]
    fn a_disconnect_reason_carries_the_close_code() {
        let info = DisconnectInfo {
            code: 4001,
            reason: "connection reset".into(),
            remote: false,
        };
        assert_eq!(
            Status::disconnected(&info).to_string(),
            "disconnected: connection reset (code 4001)"
        );
        let info = DisconnectInfo {
            code: 1006,
            reason: String::new(),
            remote: true,
        };
        assert_eq!(
            Status::disconnected(&info).to_string(),
            "disconnected: code 1006"
        );
    }

    #[test]
    fn the_log_shows_one_line_per_status_in_order() {
        let mut log = StatusLog::default();
        log.push(Status::LoggingIn);
        log.push(Status::SocketConnected);
        assert_eq!(log.text(), "logging in\nsocket connected");
    }

    #[test]
    fn a_new_message_count_replaces_the_one_just_shown() {
        let mut log = StatusLog::default();
        log.push(Status::Messages(1));
        log.push(Status::Messages(2));
        log.push(Status::Reconnecting);
        log.push(Status::Messages(3));
        assert_eq!(log.text(), "messages: 2\nreconnecting\nmessages: 3");
    }

    #[test]
    fn the_log_keeps_only_the_newest_lines() {
        let mut log = StatusLog::default();
        log.push(Status::LoggingIn);
        for _ in 0..MAX_LINES {
            log.push(Status::Reconnecting);
        }
        assert_eq!(log.text().lines().count(), MAX_LINES);
        assert!(!log.text().contains("logging in"), "{}", log.text());
    }
}
