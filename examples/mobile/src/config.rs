//! The server address, read when the app is compiled.
//!
//! Set `NAKAMA_HOST`, `NAKAMA_PORT`, `NAKAMA_SSL` or `NAKAMA_SERVER_KEY` in
//! the environment of the build, not of the running app: a phone has no
//! shell to set them in.

use bevy_nakama::prelude::ClientConfig;

/// The host when `NAKAMA_HOST` is unset: the host machine as the Android
/// emulator sees it.
#[cfg(target_os = "android")]
const DEFAULT_HOST: &str = "10.0.2.2";
/// The host when `NAKAMA_HOST` is unset: this machine.
#[cfg(not(target_os = "android"))]
const DEFAULT_HOST: &str = "127.0.0.1";
/// The port when `NAKAMA_PORT` is unset: Nakama's HTTP API.
const DEFAULT_PORT: u16 = 7350;
/// Whether SSL is on when `NAKAMA_SSL` is unset: the test server has none.
const DEFAULT_SSL: bool = false;
/// The server key when `NAKAMA_SERVER_KEY` is unset: the test server's
/// public default key.
const DEFAULT_SERVER_KEY: &str = "defaultkey";

/// The client configuration, from the `NAKAMA_*` variables set when the app
/// was built.
///
/// # Panics
///
/// If `NAKAMA_PORT` is not a port number or `NAKAMA_SSL` is neither `true`
/// nor `false`.
pub fn client_config() -> ClientConfig {
    config_from(
        option_env!("NAKAMA_HOST"),
        option_env!("NAKAMA_PORT"),
        option_env!("NAKAMA_SSL"),
        option_env!("NAKAMA_SERVER_KEY"),
    )
}

fn config_from(
    host: Option<&str>,
    port: Option<&str>,
    ssl: Option<&str>,
    server_key: Option<&str>,
) -> ClientConfig {
    let port = port.map_or(DEFAULT_PORT, |p| {
        p.parse()
            .unwrap_or_else(|_| panic!("NAKAMA_PORT must be a port number, not {p:?}"))
    });
    let use_ssl = ssl.map_or(DEFAULT_SSL, |s| {
        s.parse()
            .unwrap_or_else(|_| panic!("NAKAMA_SSL must be true or false, not {s:?}"))
    });
    ClientConfig {
        host: host.unwrap_or(DEFAULT_HOST).to_owned(),
        port,
        use_ssl,
        server_key: server_key.unwrap_or(DEFAULT_SERVER_KEY).to_owned(),
        ..ClientConfig::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_variables_give_the_test_server_defaults() {
        let config = config_from(None, None, None, None);
        assert_eq!(config.host, DEFAULT_HOST);
        assert_eq!(config.port, 7350);
        assert!(!config.use_ssl);
        assert_eq!(config.server_key, "defaultkey");
        assert!(config.auto_refresh, "reconnect relies on auto refresh");
    }

    #[test]
    #[cfg(not(target_os = "android"))]
    fn the_default_host_off_android_is_loopback() {
        assert_eq!(DEFAULT_HOST, "127.0.0.1");
    }

    #[test]
    fn set_variables_override_the_defaults() {
        let config = config_from(
            Some("192.168.1.20"),
            Some("7351"),
            Some("true"),
            Some("otherkey"),
        );
        assert_eq!(config.host, "192.168.1.20");
        assert_eq!(config.port, 7351);
        assert!(config.use_ssl);
        assert_eq!(config.server_key, "otherkey");
    }

    #[test]
    #[should_panic(expected = "NAKAMA_PORT")]
    fn a_bad_port_names_the_variable() {
        config_from(None, Some("http"), None, None);
    }

    #[test]
    #[should_panic(expected = "NAKAMA_SSL")]
    fn a_bad_ssl_flag_names_the_variable() {
        config_from(None, None, Some("yes"), None);
    }
}
