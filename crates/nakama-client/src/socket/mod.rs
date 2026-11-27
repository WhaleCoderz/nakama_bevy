//! The realtime socket: configuration, events and the wire codec.

pub(crate) mod codec;
mod config;
mod event;
mod url;

pub use config::{
    DEFAULT_CONNECT_TIMEOUT, DEFAULT_EVENT_CAPACITY, DEFAULT_HEARTBEAT_INTERVAL,
    DEFAULT_REQUEST_TIMEOUT, Protocol, SocketConfig,
};
pub use event::{DisconnectInfo, RealtimeEvent, close_code};
