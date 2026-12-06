//! Unofficial Bevy plugin for the [Nakama](https://heroiclabs.com/nakama/) game server.
//!
//! This crate is **not** affiliated with or endorsed by Heroic Labs.
//! "Nakama" is a trademark of Heroic Labs.
//!
//! New here? Start with the [`guide`].

pub mod guide;
mod realtime_messages;
mod resource;
mod session_events;
mod socket;
mod task;

pub use realtime_messages::{
    ChannelMessageReceived, ChannelPresenceChanged, MatchDataReceived, MatchPresenceChanged,
    MatchmakerMatched, NotificationsReceived, PartyClosed, PartyDataReceived, PartyJoinRequested,
    PartyJoined, PartyLeaderChanged, PartyMatchmakerTicketReceived, PartyPresenceChanged,
    PartyUpdated, SocketConnected, SocketDisconnected, SocketError, StatusPresenceChanged,
    StreamDataReceived, StreamPresenceChanged,
};
pub use resource::{Nakama, NakamaPlugin};
pub use session_events::SessionRefreshed;
pub use socket::{NakamaSocket, NakamaSystems};
pub use task::{NakamaCommandsExt, NakamaTaskDone};

/// The client this plugin is built on, for its full API (`api::*` messages,
/// `pbjson_types`, ...) without a separate, separately versioned dependency.
pub use nakama_client;

/// Everything needed to use Nakama from a Bevy app.
pub mod prelude {
    pub use crate::{
        ChannelMessageReceived, ChannelPresenceChanged, MatchDataReceived, MatchPresenceChanged,
        MatchmakerMatched, Nakama, NakamaCommandsExt, NakamaPlugin, NakamaSocket, NakamaSystems,
        NakamaTaskDone, NotificationsReceived, PartyClosed, PartyDataReceived, PartyJoinRequested,
        PartyJoined, PartyLeaderChanged, PartyMatchmakerTicketReceived, PartyPresenceChanged,
        PartyUpdated, SessionRefreshed, SocketConnected, SocketDisconnected, SocketError,
        StatusPresenceChanged, StreamDataReceived, StreamPresenceChanged,
    };
    pub use nakama_client::{
        AuthOptions, ChannelType, ClientConfig, DisconnectInfo, Error, FacebookImport,
        GameCenterCredentials, GrpcCode, Protocol, RealtimeErrorCode, Session, SocketConfig,
    };
}
