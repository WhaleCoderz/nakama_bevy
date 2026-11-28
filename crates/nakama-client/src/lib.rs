//! Unofficial community client for the [Nakama](https://heroiclabs.com/nakama/) game server.
//!
//! This crate is **not** affiliated with or endorsed by Heroic Labs.
//! "Nakama" is a trademark of Heroic Labs.

pub mod api;
mod client;
pub mod config;
pub mod error;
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
