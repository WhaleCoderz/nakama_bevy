//! [`SocketTransport`] backed by `tokio-websockets` with rustls.

use super::{ConnectFuture, ConnectRequest, Frame, FrameSink, FrameStream, SocketTransport};
use crate::{Error, GrpcCode};
use futures_util::{SinkExt, StreamExt};
use std::future::ready;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpStream;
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
    let (host, port) = host_and_port(&request.url)?;
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| map_error(tokio_websockets::Error::CannotResolveHost))?
        .collect();
    open_on(&addrs, &host, request).await
}

/// The host and port to dial, read as tokio-websockets reads them: IPv6
/// without brackets, and the scheme's port by default. Errors never quote
/// the URL.
fn host_and_port(url: &str) -> Result<(String, u16), Error> {
    let url = url::Url::parse(url).map_err(|_| invalid_url())?;
    if !matches!(url.scheme(), "ws" | "wss") {
        return Err(map_error(tokio_websockets::Error::UnsupportedScheme));
    }
    let host = url.host_str().ok_or_else(invalid_url)?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let port = url.port_or_known_default().ok_or_else(invalid_url)?;
    Ok((host.to_owned(), port))
}

fn invalid_url() -> Error {
    Error::Transport("invalid socket URL".into())
}

/// Opens the connection over the first of `addrs` that accepts a TCP
/// connection, in order, as `TcpStream::connect` dials an address list:
/// when none does, the error is the last address's. `host` names the server
/// for TLS.
async fn open_on(
    addrs: &[SocketAddr],
    host: &str,
    request: ConnectRequest,
) -> Result<(FrameSink, FrameStream), Error> {
    let connector = if request.url.starts_with("wss://") {
        let tls = match request.tls {
            Some(tls) => tls,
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
    let tcp = TcpStream::connect(addrs)
        .await
        .map_err(|error| map_error(error.into()))?;
    let stream = connector.wrap(host, tcp).await.map_err(map_error)?;
    let (socket, _) = builder.connect_on(stream).await.map_err(map_error)?;
    let (sink, stream) = socket.split();
    let sink = sink
        .sink_map_err(map_error)
        .with(|frame| ready(Ok::<_, Error>(to_message(frame))));
    let stream = stream.filter_map(|item| ready(from_message(item)));
    Ok((Box::pin(sink), Box::pin(stream)))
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
