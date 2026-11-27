//! [`SocketTransport`] backed by `tokio-websockets` with rustls.

use super::dial;
use super::{ConnectFuture, ConnectRequest, Frame, FrameSink, FrameStream, SocketTransport};
use crate::{Error, GrpcCode};
use futures_util::{SinkExt, StreamExt};
use std::future::ready;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio_rustls::TlsConnector;
use tokio_websockets::{ClientBuilder, CloseCode, Connector, Message};

/// Production socket transport. Pings and pongs are handled inside the
/// library and never reach the socket as frames.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebSocketsTransport;

impl SocketTransport for WebSocketsTransport {
    fn connect(&self, request: ConnectRequest) -> ConnectFuture {
        Box::pin(async move {
            tokio::time::timeout(request.timeout, open(request))
                .await
                .map_err(|_| Error::Timeout)?
        })
    }
}

/// Resolves the host and dials what it resolves to. The library's own
/// `connect` dials only the first address, so a refused `::1` would hide a
/// server listening on 127.0.0.1.
async fn open(request: ConnectRequest) -> Result<(FrameSink, FrameStream), Error> {
    let target = target(&request.url)?;
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((target.host.as_str(), target.port))
        .await
        .map_err(|_| map_error(tokio_websockets::Error::CannotResolveHost))?
        .collect();
    open_on(&addrs, &target, request).await
}

/// Where a socket URL points.
#[derive(Debug, PartialEq, Eq)]
struct Target {
    host: String,
    port: u16,
    /// Whether the scheme is `wss`, in any case. tokio-websockets never
    /// checks the scheme, so this alone decides whether the token travels
    /// over TLS.
    tls: bool,
}

/// Reads a socket URL as tokio-websockets reads it: IPv6 without brackets,
/// and the scheme's port by default. The scheme is parsed, so it is
/// lower-cased, and only `ws` and `wss` pass. Errors never quote the URL.
fn target(url: &str) -> Result<Target, Error> {
    let url = url::Url::parse(url).map_err(|_| invalid_url())?;
    let tls = match url.scheme() {
        "ws" => false,
        "wss" => true,
        _ => return Err(map_error(tokio_websockets::Error::UnsupportedScheme)),
    };
    let host = url.host_str().ok_or_else(invalid_url)?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = url.port_or_known_default().ok_or_else(invalid_url)?;
    Ok(Target {
        host: host.to_owned(),
        port,
        tls,
    })
}

fn invalid_url() -> Error {
    Error::Transport("invalid socket URL".into())
}

/// Opens the connection over the first of `addrs` to accept a TCP
/// connection, raced as [`dial::connect`] does: when none does, the error
/// is the one from the attempt that failed last. `target` says whether to
/// use TLS and names the server for it.
async fn open_on(
    addrs: &[SocketAddr],
    target: &Target,
    request: ConnectRequest,
) -> Result<(FrameSink, FrameStream), Error> {
    let connector = if target.tls {
        let tls = match request.tls {
            Some(tls) => upgrade_tls(tls),
            None => Arc::new(crate::tls::client_config()?),
        };
        Connector::Rustls(TlsConnector::from(tls))
    } else {
        Connector::Plain
    };
    // `InvalidUri` and every error below print without the URL, so the token
    // never reaches an error string.
    let builder = ClientBuilder::new()
        .uri(&request.url)
        .map_err(|_| invalid_url())?;
    let tcp = dial::connect(addrs)
        .await
        .map_err(|error| map_error(error.into()))?;
    let stream = connector.wrap(&target.host, tcp).await.map_err(map_error)?;
    let (socket, _) = builder.connect_on(stream).await.map_err(map_error)?;
    let (sink, stream) = socket.split();
    let sink = sink
        .sink_map_err(map_error)
        .with(|frame| ready(Ok::<_, Error>(to_message(frame))));
    let stream = stream.filter_map(|item| ready(from_message(item)));
    Ok((Box::pin(sink), Box::pin(stream)))
}

/// The only ALPN protocol a WebSocket upgrade can use.
const HTTP_1_1: &[u8] = b"http/1.1";

/// `tls` for a WebSocket upgrade. A config shared with HTTP may offer `h2`
/// over ALPN, and a server that picks it cannot take the HTTP/1.1 upgrade,
/// so a config with any ALPN protocols is cloned to offer only `http/1.1`.
/// The caller's config is left unchanged.
fn upgrade_tls(tls: Arc<rustls::ClientConfig>) -> Arc<rustls::ClientConfig> {
    if tls.alpn_protocols.is_empty() {
        return tls;
    }
    let mut upgrade = rustls::ClientConfig::clone(&tls);
    upgrade.alpn_protocols = vec![HTTP_1_1.to_vec()];
    Arc::new(upgrade)
}

/// Maps a refused upgrade to the same error shape as a failed REST call.
pub(crate) fn upgrade_rejection(status: u16) -> Error {
    let code = if status == 401 {
        GrpcCode::Unauthenticated
    } else {
        GrpcCode::Unknown
    };
    Error::Api {
        status,
        code,
        message: String::new(),
    }
}

fn map_error(error: tokio_websockets::Error) -> Error {
    use tokio_websockets::upgrade::Error as Upgrade;
    match error {
        tokio_websockets::Error::Upgrade(Upgrade::DidNotSwitchProtocols(status)) => {
            upgrade_rejection(status)
        }
        other => Error::Transport(other.to_string()),
    }
}

/// Longest close reason a WebSocket close frame can carry.
const MAX_CLOSE_REASON: usize = 123;

fn to_message(frame: Frame) -> Message {
    match frame {
        Frame::Text(text) => Message::text(text),
        Frame::Binary(bytes) => Message::binary(bytes),
        Frame::Close { code, reason } => {
            let code = CloseCode::try_from(code).ok().filter(|c| !c.is_reserved());
            let end = (0..=reason.len().min(MAX_CLOSE_REASON))
                .rev()
                .find(|&i| reason.is_char_boundary(i))
                .unwrap_or(0);
            Message::close(code, &reason[..end])
        }
    }
}

fn from_message(item: Result<Message, tokio_websockets::Error>) -> Option<Result<Frame, Error>> {
    let message = match item {
        Ok(message) => message,
        Err(error) => return Some(Err(map_error(error))),
    };
    if let Some((code, reason)) = message.as_close() {
        return Some(Ok(Frame::Close {
            code: code.into(),
            reason: reason.to_owned(),
        }));
    }
    if let Some(text) = message.as_text() {
        return Some(Ok(Frame::Text(text.to_owned())));
    }
    message
        .is_binary()
        .then(|| Ok(Frame::Binary(message.as_payload().to_vec())))
}

#[cfg(test)]
#[path = "websockets_tests.rs"]
mod tests;
