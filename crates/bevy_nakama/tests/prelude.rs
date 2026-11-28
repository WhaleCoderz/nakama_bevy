//! A game can use the client's common types through `bevy_nakama` alone,
//! without its own `nakama-client` dependency to keep in step.

use bevy_nakama::nakama_client::{api, pbjson_types};
use bevy_nakama::prelude::*;

#[test]
fn prelude_and_reexport_cover_common_client_types() {
    let error = Error::Api {
        status: 401,
        code: GrpcCode::Unauthenticated,
        message: String::new(),
    };
    let creds = GameCenterCredentials::default();
    let import = FacebookImport::default();
    let update = api::UpdateAccountRequest::default();
    let payload = pbjson_types::Struct::default();

    assert!(matches!(
        error,
        Error::Api {
            code: GrpcCode::Unauthenticated,
            ..
        }
    ));
    assert!(creds.player_id.is_empty() && import.email && update.username.is_none());
    assert!(payload.fields.is_empty());
}

#[test]
fn prelude_covers_socket_types() {
    let config = SocketConfig::default();
    let info = DisconnectInfo {
        code: 1000,
        reason: String::new(),
        remote: false,
    };
    let _ = (NakamaSystems, SocketConnected, SocketDisconnected(info));
    assert_eq!(config.protocol, Protocol::Protobuf);
    assert_eq!(
        RealtimeErrorCode::from_i32(4),
        RealtimeErrorCode::MatchNotFound
    );
    let _ = std::any::type_name::<(NakamaSocket, SocketError)>();
    assert_eq!(ChannelType::Room, ChannelType::Room);
}

#[test]
fn prelude_covers_every_realtime_message() {
    let _ = std::any::type_name::<(
        SocketError,
        MatchDataReceived,
        MatchPresenceChanged,
        MatchmakerMatched,
        NotificationsReceived,
        StatusPresenceChanged,
        (
            ChannelMessageReceived,
            ChannelPresenceChanged,
            StreamDataReceived,
            StreamPresenceChanged,
            PartyJoined,
            PartyLeaderChanged,
            PartyClosed,
            PartyJoinRequested,
            PartyMatchmakerTicketReceived,
            PartyDataReceived,
            PartyPresenceChanged,
            PartyUpdated,
        ),
    )>();
}
