//! Unofficial community client for the [Nakama](https://heroiclabs.com/nakama/) game server.
//!
//! This crate is **not** affiliated with or endorsed by Heroic Labs.
//! "Nakama" is a trademark of Heroic Labs.

pub mod api;
pub mod error;
pub mod realtime;
pub(crate) mod routes;
pub mod session;
#[cfg(any(test, feature = "test-util"))]
pub mod testing;
pub(crate) mod tls;
pub mod transport;

pub use error::{Error, GrpcCode};
pub use pbjson_types;
pub use session::{Session, SessionData};
