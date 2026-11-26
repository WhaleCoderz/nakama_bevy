//! The [`Nakama`] resource and the [`NakamaPlugin`] that wires everything up.

use crate::session_events::{SessionRefreshReceiver, SessionRefreshed, forward_session_refreshed};
use crate::task::poll_nakama_tasks;
use bevy::prelude::*;
use nakama_client::{Client, ClientConfig};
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

/// Adds the [`Nakama`] resource, task polling and [`SessionRefreshed`] messages.
///
/// Requires Bevy's `TaskPoolPlugin` (in `DefaultPlugins` and `MinimalPlugins`), because requests run on `IoTaskPool`.
pub struct NakamaPlugin {
    source: Mutex<Option<Source>>,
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
        }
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
        app.insert_resource(SessionRefreshReceiver::new(client.session_refreshed()))
            .insert_resource(Nakama(client))
            .add_message::<SessionRefreshed>()
            .add_systems(PreUpdate, (poll_nakama_tasks, forward_session_refreshed));
    }
}
