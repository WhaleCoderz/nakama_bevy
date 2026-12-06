//! Socket configuration.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

/// Default interval between heartbeat pings: 5 seconds.
pub const DEFAULT_HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5);
/// Default time to wait for the reply to a socket request: 15 seconds.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Default time to wait for the WebSocket connection to open: 10 seconds.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Default capacity of the realtime event channel: 256 events.
pub const DEFAULT_EVENT_CAPACITY: usize = 256;

/// Wire format of the realtime socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Protocol {
    /// Protobuf in binary frames (the default).
    #[default]
    Protobuf,
    /// JSON in text frames, with proto field names.
    Json,
}

/// Settings for one realtime socket.
#[derive(Clone)]
pub struct SocketConfig {
    /// Wire format. Defaults to [`Protocol::Protobuf`].
    pub protocol: Protocol,
    /// Heartbeat interval; `None` turns the heartbeat off. Defaults to
    /// [`DEFAULT_HEARTBEAT_INTERVAL`] (5 s).
    ///
    /// A heartbeat ping is due one interval after the older of the last frame
    /// sent and the last frame received, so after a full interval with
    /// nothing sent or nothing received. While a request awaits its reply, no
    /// heartbeat ping goes out: a pending request fails at
    /// [`request_timeout`](Self::request_timeout) instead. If a ping's pong
    /// does not arrive within the next interval, the socket closes the
    /// connection with
    /// [`close_code::HEARTBEAT_FAILURE`](crate::socket::close_code::HEARTBEAT_FAILURE)
    /// (4000) and emits
    /// [`RealtimeEvent::Disconnected`](crate::socket::RealtimeEvent::Disconnected).
    /// So a connection that goes quiet and dies with no request pending is
    /// reported within two intervals.
    ///
    /// This departs from nakama-cpp, which pings only when nothing was
    /// *sent*. A streaming game sends every frame and never goes idle, so a
    /// connection that accepts writes but delivers nothing would go
    /// unnoticed. Here, sending alone does not postpone the ping: traffic must
    /// flow both ways.
    ///
    /// The interval is also how long any ping waits for its pong, whether the
    /// heartbeat sent it or [`Socket::ping`](crate::Socket::ping) did to check
    /// the connection on demand. A value below the round-trip time therefore
    /// always closes the connection with 4000. `Some(Duration::ZERO)` turns
    /// the heartbeat off, as `None` does. With the heartbeat off, a ping waits
    /// [`request_timeout`](Self::request_timeout) for its pong.
    ///
    /// nakama-cpp: `setHeartbeatIntervalMs`.
    pub heartbeat_interval: Option<Duration>,
    /// Time to wait for a reply to a request. Defaults to
    /// [`DEFAULT_REQUEST_TIMEOUT`] (15 s).
    ///
    /// The timeout also bounds each frame write. A write that runs out of
    /// time, as when the peer stopped reading, closes the socket with
    /// [`close_code::TRANSPORT_ERROR`](crate::socket::close_code::TRANSPORT_ERROR)
    /// (4001), emits
    /// [`RealtimeEvent::Disconnected`](crate::socket::RealtimeEvent::Disconnected)
    /// and sends no close frame.
    pub request_timeout: Duration,
    /// Time to wait for the connection to open. Defaults to
    /// [`DEFAULT_CONNECT_TIMEOUT`] (10 s).
    pub connect_timeout: Duration,
    /// Capacity of the event channel. Defaults to [`DEFAULT_EVENT_CAPACITY`]
    /// (256); a slow consumer loses the oldest events. A capacity of 0 is
    /// raised to 1.
    pub event_capacity: usize,
    /// TLS settings for `wss`. `None` uses the crate's default configuration.
    pub tls: Option<Arc<rustls::ClientConfig>>,
}

impl Default for SocketConfig {
    fn default() -> Self {
        Self {
            protocol: Protocol::default(),
            heartbeat_interval: Some(DEFAULT_HEARTBEAT_INTERVAL),
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            event_capacity: DEFAULT_EVENT_CAPACITY,
            tls: None,
        }
    }
}

impl fmt::Debug for SocketConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tls = if self.tls.is_some() {
            "Some(..)"
        } else {
            "None"
        };
        f.debug_struct("SocketConfig")
            .field("protocol", &self.protocol)
            .field("heartbeat_interval", &self.heartbeat_interval)
            .field("request_timeout", &self.request_timeout)
            .field("connect_timeout", &self.connect_timeout)
            .field("event_capacity", &self.event_capacity)
            .field("tls", &format_args!("{tls}"))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_config_defaults() {
        let c = SocketConfig::default();
        assert_eq!(c.protocol, Protocol::Protobuf);
        assert_eq!(c.heartbeat_interval, Some(Duration::from_secs(5)));
        assert_eq!(c.request_timeout, DEFAULT_REQUEST_TIMEOUT);
        assert_eq!(c.connect_timeout, DEFAULT_CONNECT_TIMEOUT);
        assert_eq!(c.event_capacity, DEFAULT_EVENT_CAPACITY);
        assert!(c.tls.is_none());
    }

    #[test]
    fn debug_prints_tls_as_presence_only() {
        let mut c = SocketConfig::default();
        assert!(format!("{c:?}").contains("tls: None"));
        c.tls = Some(std::sync::Arc::new(crate::tls::client_config().unwrap()));
        assert!(format!("{c:?}").contains("tls: Some(..)"));
    }
}
