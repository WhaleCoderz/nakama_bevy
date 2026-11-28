//! The [`Nakama`] resource and the [`NakamaPlugin`] that wires everything up.

use crate::realtime_messages::*;
use crate::session_events::{SessionRefreshReceiver, SessionRefreshed, forward_session_refreshed};
use crate::socket::{
    NakamaSocket, NakamaSystems, SocketEventReceiver, forward_socket_events, ping_on_resume,
};
use crate::task::poll_nakama_tasks;
use bevy::prelude::*;
use bevy::window::AppLifecycle;
use nakama_client::{Client, ClientConfig, Socket, SocketConfig};
use std::ops::Deref;
use std::sync::Mutex;

/// The Nakama [`Client`], available as a Bevy resource. Derefs to the client.
#[derive(Resource, Clone)]
pub struct Nakama(pub Client);

impl Deref for Nakama {
    type Target = Client;

    fn deref(&self) -> &Client {
        &self.0
    }
}

enum Source {
    Config(ClientConfig),
    Client(Client),
}

/// Adds the [`Nakama`] and [`NakamaSocket`] resources, task polling, [`SessionRefreshed`] and
/// realtime socket messages, and the resume ping.
///
/// Requires Bevy's `TaskPoolPlugin` (in `DefaultPlugins` and `MinimalPlugins`), because requests run on `IoTaskPool`.
pub struct NakamaPlugin {
    source: Mutex<Option<Source>>,
    socket_config: SocketConfig,
    socket: Mutex<Option<Socket>>,
}

impl NakamaPlugin {
    /// Builds the client from `config` when the plugin is added.
    ///
    /// The plugin panics in `build` if the client cannot be created.
    pub fn new(config: ClientConfig) -> Self {
        Self::from_source(Source::Config(config))
    }

    /// Uses a prebuilt client, for tests and custom transports.
    pub fn from_client(client: Client) -> Self {
        Self::from_source(Source::Client(client))
    }

    fn from_source(source: Source) -> Self {
        Self {
            source: Mutex::new(Some(source)),
            socket_config: SocketConfig::default(),
            socket: Mutex::new(None),
        }
    }

    /// Creates the realtime socket from `config` instead of the default.
    #[must_use]
    pub fn with_socket_config(mut self, config: SocketConfig) -> Self {
        self.socket_config = config;
        self
    }

    /// Uses a prebuilt socket, for tests and custom transports.
    ///
    /// It replaces the socket the plugin would build from
    /// [`with_socket_config`](Self::with_socket_config), and it must come from
    /// the plugin's own [`Client`].
    #[must_use]
    pub fn with_socket(self, socket: Socket) -> Self {
        *self.socket.lock().expect("plugin socket lock poisoned") = Some(socket);
        self
    }
}

impl Plugin for NakamaPlugin {
    fn build(&self, app: &mut App) {
        let source = self
            .source
            .lock()
            .expect("plugin source lock poisoned")
            .take()
            .expect("NakamaPlugin was already built");
        let client = match source {
            Source::Client(client) => client,
            Source::Config(config) => Client::new(config)
                .unwrap_or_else(|error| panic!("NakamaPlugin: cannot create client: {error}")),
        };
        let socket = self
            .socket
            .lock()
            .expect("plugin socket lock poisoned")
            .take()
            .unwrap_or_else(|| client.create_socket(self.socket_config.clone()));
        app.insert_resource(SessionRefreshReceiver::new(client.session_refreshed()))
            .insert_resource(SocketEventReceiver::new(socket.events()))
            .insert_resource(NakamaSocket(socket))
            .insert_resource(Nakama(client))
            .add_message::<SessionRefreshed>()
            .add_message::<AppLifecycle>()
            .add_systems(
                PreUpdate,
                (
                    poll_nakama_tasks,
                    forward_session_refreshed,
                    forward_socket_events,
                    ping_on_resume,
                )
                    .in_set(NakamaSystems),
            );
        register_realtime_messages(app);
    }
}

fn register_realtime_messages(app: &mut App) {
    app.add_message::<SocketConnected>()
        .add_message::<SocketDisconnected>()
        .add_message::<SocketError>()
        .add_message::<MatchDataReceived>()
        .add_message::<MatchPresenceChanged>()
        .add_message::<MatchmakerMatched>()
        .add_message::<NotificationsReceived>()
        .add_message::<StatusPresenceChanged>()
        .add_message::<ChannelMessageReceived>()
        .add_message::<ChannelPresenceChanged>()
        .add_message::<StreamDataReceived>()
        .add_message::<StreamPresenceChanged>()
        .add_message::<PartyJoined>()
        .add_message::<PartyLeaderChanged>()
        .add_message::<PartyClosed>()
        .add_message::<PartyJoinRequested>()
        .add_message::<PartyMatchmakerTicketReceived>()
        .add_message::<PartyDataReceived>()
        .add_message::<PartyPresenceChanged>()
        .add_message::<PartyUpdated>();
}
