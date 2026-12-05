//! Unofficial community client for the [Nakama](https://heroiclabs.com/nakama/) game server.
//!
//! This crate is **not** affiliated with or endorsed by Heroic Labs.
//! "Nakama" is a trademark of Heroic Labs.
//!
//! It has no Bevy dependency. Bevy games use it through the `bevy_nakama` plugin, whose `guide`
//! module walks through sessions, the realtime socket, mobile, purchases and errors.
//!
//! # Quickstart
//!
//! [`Client`] makes the REST calls and [`Socket`] holds the realtime connection. Every endpoint
//! and socket request returns a `Send + 'static` future that runs on any executor. This example
//! uses tokio, and
//! needs a Nakama 3.42 server on `127.0.0.1:7350` with the key `defaultkey`, which is what
//! [`ClientConfig::default`] points at:
//!
//! ```no_run
//! use nakama_client::{AuthOptions, ChannelType, Client, ClientConfig, RealtimeEvent, SocketConfig};
//! use tokio::sync::broadcast::error::RecvError;
//!
//! #[tokio::main]
//! async fn main() -> Result<(), nakama_client::Error> {
//!     let client = Client::new(ClientConfig::default())?;
//!
//!     // A device id is 10-128 characters. Store it and reuse it, so that
//!     // the player keeps their account.
//!     let session = client
//!         .authenticate_device("my-device-id-0001", AuthOptions::default())
//!         .await?;
//!     let account = client.get_account(&session).await?;
//!     let username = account.user.map(|user| user.username).unwrap_or_default();
//!     println!("logged in as {username} ({})", session.user_id());
//!
//!     let socket = client.create_socket(SocketConfig::default());
//!     // Subscribe before joining, so that no event is missed.
//!     let mut events = socket.events();
//!     socket.connect(&session, true).await?;
//!     let lobby = socket.join_chat("lobby", ChannelType::Room, None, None).await?;
//!     socket.write_chat_message(&lobby.id, r#"{"text":"hello"}"#).await?;
//!     // The sender also receives its own message.
//!     loop {
//!         match events.recv().await {
//!             Ok(RealtimeEvent::ChannelMessage(message)) => {
//!                 println!("{}: {}", message.username, message.content);
//!                 break;
//!             }
//!             // The connection ended before the message came back.
//!             Ok(RealtimeEvent::Disconnected(info)) => {
//!                 return Err(nakama_client::Error::Disconnected(info));
//!             }
//!             Ok(_) | Err(RecvError::Lagged(_)) => {}
//!             Err(RecvError::Closed) => break,
//!         }
//!     }
//!     socket.disconnect().await
//! }
//! ```
//!
//! With [`ClientConfig::auto_refresh`] on, the default, every call that needs a session
//! refreshes it when its token is about to expire. Most calls also refresh it and resend once
//! after a 401; calls that verify a third-party credential, and [`Client::rpc`] and the calls to a
//! purchase provider registered on the server (except on Nakama's own `Auth token invalid`), do not.
//! [`Client::session_refreshed`] announces each refresh so the game can store the new tokens, and
//! [`Error::SessionExpired`] means the refresh token has expired too: authenticate again.
//! [`Session`] and [`ClientConfig`] print their secrets as `<redacted>` in `Debug`. Never log a
//! token yourself.
//!
//! # TLS
//!
//! HTTPS and WSS use rustls with the `ring` provider and the Mozilla roots bundled through
//! `webpki-roots`. The `platform-verifier` feature checks certificates with the operating
//! system's verifier instead, through `rustls-platform-verifier`.

pub mod api;
mod client;
pub mod config;
pub mod error;
#[cfg(doctest)]
mod non_exhaustive_pins;
pub mod realtime;
pub(crate) mod routes;
pub(crate) mod runtime;
pub mod session;
pub mod socket;
#[cfg(any(test, feature = "test-util"))]
pub mod testing;
pub(crate) mod tls;
pub mod transport;

pub use client::{AuthOptions, Client, FacebookImport, GameCenterCredentials, HttpKey};
pub use config::ClientConfig;
pub use error::{Error, GrpcCode, RealtimeErrorCode};
pub use pbjson_types;
pub use session::{Session, SessionData};
pub use socket::{ChannelType, DisconnectInfo, Protocol, RealtimeEvent, Socket, SocketConfig};
