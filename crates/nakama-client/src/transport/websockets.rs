//! [`SocketTransport`] backed by `tokio-websockets` with rustls.

use super::{ConnectFuture, ConnectRequest, Frame, FrameSink, FrameStream, SocketTransport};
use crate::{Error, GrpcCode};
use futures_util::{SinkExt, StreamExt};
use std::future::ready;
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

async fn open(request: ConnectRequest) -> Result<(FrameSink, FrameStream), Error> {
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
        .map_err(|_| Error::Transport("invalid socket URL".into()))?;
    let (socket, _) = builder
        .connector(&connector)
        .connect()
        .await
        .map_err(map_error)?;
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
