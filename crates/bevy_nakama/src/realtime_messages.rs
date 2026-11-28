//! Bevy messages for the realtime socket's server-pushed events.
//!
//! Systems that read these messages must run every frame and must not be gated
//! by states or run conditions: a Bevy message lasts about two frames, then it
//! is dropped.

use bevy::prelude::*;
use nakama_client::{DisconnectInfo, api, realtime};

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

/// A message was posted, edited or removed in a chat channel the user is in.
///
/// See [`nakama_client::RealtimeEvent::ChannelMessage`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct ChannelMessageReceived(pub api::ChannelMessage);

/// Users joined or left a chat channel the user is in.
///
/// See [`nakama_client::RealtimeEvent::ChannelPresence`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct ChannelPresenceChanged(pub realtime::ChannelPresenceEvent);

/// Data was sent to a stream the user is in.
///
/// See [`nakama_client::RealtimeEvent::StreamData`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct StreamDataReceived(pub realtime::StreamData);

/// Users joined or left a stream the user is in.
///
/// See [`nakama_client::RealtimeEvent::StreamPresence`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct StreamPresenceChanged(pub realtime::StreamPresenceEvent);

/// The user joined a party; this is its snapshot. The creator of a party gets one too.
///
/// See [`nakama_client::RealtimeEvent::Party`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyJoined(pub realtime::Party);

/// The party has a new leader.
///
/// See [`nakama_client::RealtimeEvent::PartyLeader`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyLeaderChanged(pub realtime::PartyLeader);

/// The leader closed a party the user is in, or removed the user from it.
///
/// See [`nakama_client::RealtimeEvent::PartyClose`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyClosed(pub realtime::PartyClose);

/// Users asked to join a closed party the user leads.
///
/// See [`nakama_client::RealtimeEvent::PartyJoinRequest`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyJoinRequested(pub realtime::PartyJoinRequest);

/// The leader started matchmaking for a party the user is in.
///
/// See [`nakama_client::RealtimeEvent::PartyMatchmakerTicket`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyMatchmakerTicketReceived(pub realtime::PartyMatchmakerTicket);

/// A member sent data to a party the user is in.
///
/// See [`nakama_client::RealtimeEvent::PartyData`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyDataReceived(pub realtime::PartyData);

/// Users joined or left a party the user is in. Each member also gets its own join.
///
/// See [`nakama_client::RealtimeEvent::PartyPresence`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyPresenceChanged(pub realtime::PartyPresenceEvent);

/// The leader updated a party the user is in.
///
/// See [`nakama_client::RealtimeEvent::PartyUpdate`].
///
/// Systems reading network messages must run every frame (a message lasts
/// about two frames) and must not be gated by states or run conditions.
#[derive(Message, Clone, Debug)]
pub struct PartyUpdated(pub realtime::PartyUpdate);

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
