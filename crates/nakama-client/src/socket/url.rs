//! Builds the realtime socket URL.

use crate::{ClientConfig, Protocol};
use ::url::form_urlencoded::byte_serialize;

/// Builds `ws(s)://host:port/ws?token=..&status=..[&format=protobuf]`.
///
/// The token is URL-encoded. `format` is omitted for JSON, which is the
/// server's default.
// Used by the socket, which lands with the next task.
#[allow(dead_code)]
pub(crate) fn socket_url(
    config: &ClientConfig,
    token: &str,
    create_status: bool,
    protocol: Protocol,
) -> String {
    let scheme = if config.use_ssl { "wss" } else { "ws" };
    let token: String = byte_serialize(token.as_bytes()).collect();
    let mut url = format!(
        "{scheme}://{}:{}/ws?token={token}&status={create_status}",
        config.host, config.port
    );
    if protocol == Protocol::Protobuf {
        url.push_str("&format=protobuf");
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClientConfig, Protocol};

    #[test]
    fn url_for_protobuf_over_tls() {
        let cfg = ClientConfig {
            host: "example.com".into(),
            port: 443,
            use_ssl: true,
            ..Default::default()
        };
        assert_eq!(
            socket_url(&cfg, "h.p.s", true, Protocol::Protobuf),
            "wss://example.com:443/ws?token=h.p.s&status=true&format=protobuf"
        );
    }

    #[test]
    fn url_for_json_omits_format() {
        let cfg = ClientConfig::default();
        assert_eq!(
            socket_url(&cfg, "h.p.s", false, Protocol::Json),
            "ws://127.0.0.1:7350/ws?token=h.p.s&status=false"
        );
    }

    #[test]
    fn url_encodes_the_token() {
        let cfg = ClientConfig::default();
        let url = socket_url(&cfg, "a b&c=d", true, Protocol::Json);
        assert!(url.contains("token=a+b%26c%3Dd&status=true"), "{url}");
    }
}
