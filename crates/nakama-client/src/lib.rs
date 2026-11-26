//! Unofficial community client for the [Nakama](https://heroiclabs.com/nakama/) game server.
//!
//! This crate is **not** affiliated with or endorsed by Heroic Labs.
//! "Nakama" is a trademark of Heroic Labs.

pub mod api;
pub mod realtime;
pub(crate) mod routes;
pub mod transport;

pub use pbjson_types;
