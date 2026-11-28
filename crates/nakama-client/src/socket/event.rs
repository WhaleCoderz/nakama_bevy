//! Events the server pushes to a realtime socket, and disconnect details.

use crate::api;
use crate::realtime::{self, envelope};

/// Close codes the client uses when it ends a connection itself.
pub mod close_code {
    /// Normal closure, as defined by RFC 6455.
    pub const NORMAL_CLOSURE: u16 = 1000;
    /// The server stopped answering heartbeat pings.
    pub const HEARTBEAT_FAILURE: u16 = 4000;
    /// The transport failed while reading or writing.
    pub const TRANSPORT_ERROR: u16 = 4001;
}

/// Why and how a socket disconnected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisconnectInfo {
    /// WebSocket close code; see [`close_code`] for the codes the client sets.
    pub code: u16,
    /// Close reason, possibly empty.
    pub reason: String,
    /// `true` when the server closed the connection, `false` when the client did.
    pub remote: bool,
}

/// An event on a realtime socket that is not the reply to a request.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum RealtimeEvent {
    /// The socket connected.
    Connected,
    /// The socket disconnected.
    Disconnected(DisconnectInfo),
    /// The server pushed an error that belongs to no request.
    Error(realtime::Error),
    /// A message was posted, edited or removed in a chat channel the user is in.
    ///
    /// `code` is 0 for a new message, 1 for an edit and 2 for a removal, whose
    /// `content` is `{}`. The sender also receives its own messages.
    ChannelMessage(api::ChannelMessage),
    /// Users joined or left a chat channel the user is in.
    ///
    /// A visible joiner also receives its own join, while a hidden joiner
    /// receives none.
    ChannelPresence(realtime::ChannelPresenceEvent),
    /// Data was sent to a match the user is in.
    MatchData(realtime::MatchData),
    /// Users joined or left a match the user is in.
    MatchPresence(realtime::MatchPresenceEvent),
    /// The matchmaker found a match.
    MatchmakerMatched(realtime::MatchmakerMatched),
    /// The user received notifications.
    Notifications(realtime::Notifications),
    /// Followed users changed their online status.
    StatusPresence(realtime::StatusPresenceEvent),
    /// Data was sent to a stream the user is in.
    ///
    /// Only server code joins a user to a stream and sends to it.
    /// `sender` is `None` when the server runtime sent the data.
    StreamData(realtime::StreamData),
    /// Users joined or left a stream the user is in.
    ///
    /// Only server code joins a user to a stream.
    /// A visible joiner also receives its own join. A hidden member's joins
    /// and leaves raise no event, but a hidden member still receives the
    /// stream's data and presence events.
    StreamPresence(realtime::StreamPresenceEvent),
    /// The user joined a party; this is its snapshot.
    ///
    /// The snapshot omits `hidden` and `label`, which the server leaves out.
    /// The party's [`RealtimeEvent::PartyData`] and
    /// [`RealtimeEvent::PartyPresence`] events can arrive before it.
    ///
    /// On Nakama 3.42 the creator of a party also receives this event, right
    /// after [`Socket::create_party`] resolves.
    ///
    /// [`Socket::create_party`]: super::Socket::create_party
    Party(realtime::Party),
    /// The leader closed a party the user is in, or removed the user from it.
    PartyClose(realtime::PartyClose),
    /// A member sent data to a party the user is in.
    PartyData(realtime::PartyData),
    /// Users joined or left a party the user is in.
    ///
    /// Every member also receives its own join, even though the party's
    /// snapshot already lists it, so do not add it twice.
    PartyPresence(realtime::PartyPresenceEvent),
    /// The leader updated a party the user is in.
    PartyUpdate(realtime::PartyUpdate),
    /// The party has a new leader.
    PartyLeader(realtime::PartyLeader),
    /// Users asked to join a closed party the user leads.
    PartyJoinRequest(realtime::PartyJoinRequest),
    /// The leader started matchmaking for a party the user is in.
    ///
    /// Only the members other than the leader receive this event; the leader
    /// gets the ticket as the reply to [`Socket::add_matchmaker_party`].
    /// Only the leader can cancel the ticket, with
    /// [`Socket::remove_matchmaker_party`].
    ///
    /// [`Socket::add_matchmaker_party`]: super::Socket::add_matchmaker_party
    /// [`Socket::remove_matchmaker_party`]: super::Socket::remove_matchmaker_party
    PartyMatchmakerTicket(realtime::PartyMatchmakerTicket),
}

impl RealtimeEvent {
    /// Maps a server-push message to its event; `None` for any other message.
    pub(crate) fn from_push(message: envelope::Message) -> Option<RealtimeEvent> {
        match message {
            envelope::Message::Error(m) => Some(Self::Error(m)),
            envelope::Message::ChannelMessage(m) => Some(Self::ChannelMessage(m)),
            envelope::Message::ChannelPresenceEvent(m) => Some(Self::ChannelPresence(m)),
            envelope::Message::MatchData(m) => Some(Self::MatchData(m)),
            envelope::Message::MatchPresenceEvent(m) => Some(Self::MatchPresence(m)),
            envelope::Message::MatchmakerMatched(m) => Some(Self::MatchmakerMatched(m)),
            envelope::Message::Notifications(m) => Some(Self::Notifications(m)),
            envelope::Message::StatusPresenceEvent(m) => Some(Self::StatusPresence(m)),
            envelope::Message::StreamData(m) => Some(Self::StreamData(m)),
            envelope::Message::StreamPresenceEvent(m) => Some(Self::StreamPresence(m)),
            envelope::Message::Party(m) => Some(Self::Party(m)),
            envelope::Message::PartyClose(m) => Some(Self::PartyClose(m)),
            envelope::Message::PartyData(m) => Some(Self::PartyData(m)),
            envelope::Message::PartyPresenceEvent(m) => Some(Self::PartyPresence(m)),
            envelope::Message::PartyUpdate(m) => Some(Self::PartyUpdate(m)),
            envelope::Message::PartyLeader(m) => Some(Self::PartyLeader(m)),
            envelope::Message::PartyJoinRequest(m) => Some(Self::PartyJoinRequest(m)),
            envelope::Message::PartyMatchmakerTicket(m) => Some(Self::PartyMatchmakerTicket(m)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_push_maps_server_pushes_only() {
        use envelope::Message as M;
        let pushes = [
            (M::Error(Default::default()), "Error"),
            (M::ChannelMessage(Default::default()), "ChannelMessage"),
            (
                M::ChannelPresenceEvent(Default::default()),
                "ChannelPresence",
            ),
            (M::MatchData(Default::default()), "MatchData"),
            (M::MatchPresenceEvent(Default::default()), "MatchPresence"),
            (
                M::MatchmakerMatched(Default::default()),
                "MatchmakerMatched",
            ),
            (M::Notifications(Default::default()), "Notifications"),
            (M::StatusPresenceEvent(Default::default()), "StatusPresence"),
            (M::StreamData(Default::default()), "StreamData"),
            (M::StreamPresenceEvent(Default::default()), "StreamPresence"),
            (M::Party(Default::default()), "Party"),
            (M::PartyClose(Default::default()), "PartyClose"),
            (M::PartyData(Default::default()), "PartyData"),
            (M::PartyPresenceEvent(Default::default()), "PartyPresence"),
            (M::PartyUpdate(Default::default()), "PartyUpdate"),
            (M::PartyLeader(Default::default()), "PartyLeader"),
            (M::PartyJoinRequest(Default::default()), "PartyJoinRequest"),
            (
                M::PartyMatchmakerTicket(Default::default()),
                "PartyMatchmakerTicket",
            ),
        ];
        for (message, name) in pushes {
            let event = RealtimeEvent::from_push(message).expect(name);
            assert!(format!("{event:?}").starts_with(name), "{name}: {event:?}");
        }
        assert!(RealtimeEvent::from_push(M::Pong(Default::default())).is_none());
        assert!(RealtimeEvent::from_push(M::ChannelJoin(Default::default())).is_none());
    }
}
