//! Client configuration and its defaults.

use std::fmt;
use std::time::Duration;

/// Default server key, Nakama's out-of-the-box `socket.server_key`.
pub const DEFAULT_SERVER_KEY: &str = "defaultkey";
/// Default server host.
pub const DEFAULT_HOST: &str = "127.0.0.1";
/// Default port of Nakama's HTTP API.
pub const DEFAULT_PORT: u16 = 7350;
/// Whether HTTPS is used by default.
pub const DEFAULT_USE_SSL: bool = false;
/// Default time to wait for each HTTP response.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// Whether sessions are refreshed automatically by default.
pub const DEFAULT_AUTO_REFRESH: bool = true;
/// Default window before token expiry in which a session is refreshed.
pub const DEFAULT_AUTO_REFRESH_THRESHOLD: Duration = Duration::from_secs(15);

/// Connection settings of a [`Client`](crate::Client).
///
/// `Debug` redacts `server_key`.
#[derive(Clone)]
pub struct ClientConfig {
    /// Server key, sent as HTTP Basic credentials by authenticate and refresh calls.
    pub server_key: String,
    /// Server host name or IP address.
    pub host: String,
    /// Port of the server's HTTP API.
    pub port: u16,
    /// Use `https` instead of `http`.
    pub use_ssl: bool,
    /// Maximum time to wait for each HTTP response.
    pub timeout: Duration,
    /// Refresh sessions automatically before authenticated calls.
    pub auto_refresh: bool,
    /// Refresh a session when its auth token expires within this window.
    pub auto_refresh_threshold: Duration,
}

impl Default for ClientConfig {
    fn default() -> Self {
        ClientConfig {
            server_key: DEFAULT_SERVER_KEY.to_owned(),
            host: DEFAULT_HOST.to_owned(),
            port: DEFAULT_PORT,
            use_ssl: DEFAULT_USE_SSL,
            timeout: DEFAULT_TIMEOUT,
            auto_refresh: DEFAULT_AUTO_REFRESH,
            auto_refresh_threshold: DEFAULT_AUTO_REFRESH_THRESHOLD,
        }
    }
}

impl fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientConfig")
            .field("server_key", &"<redacted>")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("use_ssl", &self.use_ssl)
            .field("timeout", &self.timeout)
            .field("auto_refresh", &self.auto_refresh)
            .field("auto_refresh_threshold", &self.auto_refresh_threshold)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_documented_values() {
        let config = ClientConfig::default();
        assert_eq!(config.server_key, "defaultkey");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 7350);
        assert!(!config.use_ssl);
        assert_eq!(config.timeout, Duration::from_secs(10));
        assert!(config.auto_refresh);
        assert_eq!(config.auto_refresh_threshold, Duration::from_secs(15));
    }

    #[test]
    fn config_debug_redacts_server_key() {
        let config = ClientConfig {
            server_key: "super-secret-key-123".to_owned(),
            host: "nakama.example.com".to_owned(),
            ..ClientConfig::default()
        };
        let shown = format!("{config:?}");
        assert!(!shown.contains("super-secret-key-123"), "{shown}");
        assert!(shown.contains("<redacted>"), "{shown}");
        assert!(shown.contains("nakama.example.com"), "{shown}");
    }
}
