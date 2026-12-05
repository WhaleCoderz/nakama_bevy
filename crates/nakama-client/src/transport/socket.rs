//! The WebSocket transport seam: frames, connect requests and the transport trait.

use crate::Error;
use futures_core::Stream;
use futures_sink::Sink;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

/// One WebSocket frame, as seen by the realtime socket.
///
/// `Debug` is safe to log: a frame never holds the socket URL or token.
///
/// This enum is `#[non_exhaustive]`: a `match` needs a wildcard arm, because a minor release
/// may add variants. A transport's sink that is handed a variant it does not support returns
/// `Error::Transport`, as for any other write failure.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Frame {
    /// A text frame. Carries one JSON envelope.
    Text(String),
    /// A binary frame. Carries one protobuf envelope.
    Binary(Vec<u8>),
    /// A close frame with its status code and reason.
    Close {
        /// WebSocket close status code.
        code: u16,
        /// Close reason sent by the peer, possibly empty.
        reason: String,
    },
}

/// The write half of an open WebSocket connection.
pub type FrameSink = Pin<Box<dyn Sink<Frame, Error = Error> + Send>>;
/// The read half of an open WebSocket connection. Ends when the peer closes.
pub type FrameStream = Pin<Box<dyn Stream<Item = Result<Frame, Error>> + Send>>;

/// The future returned by [`SocketTransport::connect`].
pub type ConnectFuture =
    Pin<Box<dyn Future<Output = Result<(FrameSink, FrameStream), Error>> + Send>>;

/// What a transport needs to open one WebSocket connection.
///
/// `Debug` prints the URL without its query string, because the query holds the
/// session token.
///
/// The socket builds this request and a transport only reads it, and a minor release may add
/// fields, so the struct is `#[non_exhaustive]`.
#[derive(Clone)]
#[non_exhaustive]
pub struct ConnectRequest {
    /// Absolute `ws://` or `wss://` URL, including the token in its query.
    pub url: String,
    /// TLS settings for `wss://`. `None` uses this crate's default config.
    pub tls: Option<Arc<rustls::ClientConfig>>,
    /// Maximum time to wait for the connection to open.
    pub timeout: Duration,
}

impl fmt::Debug for ConnectRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let url = match self.url.split_once('?') {
            Some((base, _)) => format!("{base}?<redacted>"),
            None => self.url.clone(),
        };
        f.debug_struct("ConnectRequest")
            .field("url", &url)
            .field("tls", &self.tls.as_ref().map(|_| "<custom>"))
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// Opens WebSocket connections. Implemented by
/// [`WebSocketsTransport`](super::WebSocketsTransport) and test fakes.
///
/// # Close contract
///
/// Once the stream yields a server [`Frame::Close`], the socket writes no
/// close frame of its own. It drops the stream half first, then calls
/// `poll_close` on the sink for at most one second, then drops the sink. The
/// transport must answer the server's close with exactly one reply close
/// frame, written by the time that `poll_close` completes.
///
/// On every other end of a connection the sink is dropped without a
/// `poll_close` call.
pub trait SocketTransport: Send + Sync {
    /// Opens a connection. Timeouts and failures are errors; a refused
    /// upgrade is an [`Error::Api`] with the HTTP status.
    fn connect(&self, request: ConnectRequest) -> ConnectFuture;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connect_request_debug_redacts_query() {
        let r = ConnectRequest {
            url: "ws://h:1/ws?token=SECRET&status=true".into(),
            tls: None,
            timeout: Duration::from_secs(1),
        };
        let s = format!("{r:?}");
        assert!(
            !s.contains("SECRET") && s.contains("ws://h:1/ws?<redacted>"),
            "{s}"
        );
    }
}
