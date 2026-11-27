//! Bevy messages for the realtime socket's server-pushed events.
//!
//! Systems that read these messages must run every frame and must not be gated
//! by states or run conditions: a Bevy message lasts about two frames, then it
//! is dropped.

use bevy::prelude::*;
use nakama_client::{DisconnectInfo, realtime};

/// The realtime socket connected.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct SocketConnected;

/// The realtime socket disconnected, with the reason.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct SocketDisconnected(pub DisconnectInfo);

/// The server pushed an error that belongs to no request.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct SocketError(pub realtime::Error);

/// Data was sent to a match the user is in.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct MatchDataReceived(pub realtime::MatchData);

/// Users joined or left a match the user is in.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct MatchPresenceChanged(pub realtime::MatchPresenceEvent);

/// The matchmaker found a match.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct MatchmakerMatched(pub realtime::MatchmakerMatched);

/// The user received notifications.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct NotificationsReceived(pub realtime::Notifications);

/// Followed users changed their online status.
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct StatusPresenceChanged(pub realtime::StatusPresenceEvent);

#[cfg(test)]
mod tests {
    use super::*;
    use nakama_client::realtime::matchmaker_matched;

    #[test]
    fn matchmaker_matched_debug_hides_the_token() {
        let matched = realtime::MatchmakerMatched {
            id: Some(matchmaker_matched::Id::Token("SECRET-TOKEN".into())),
            ..Default::default()
        };
        let debug = format!("{:?}", MatchmakerMatched(matched));
        assert!(!debug.contains("SECRET-TOKEN"), "{debug}");
        assert!(debug.contains("Token(<redacted>)"), "{debug}");
    }
}
