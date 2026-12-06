//! The transport seams: HTTP requests and WebSocket connections.

mod dial;
mod reqwest;
mod socket;
mod websockets;

pub use self::reqwest::ReqwestTransport;
pub use self::socket::{
    ConnectFuture, ConnectRequest, Frame, FrameSink, FrameStream, SocketTransport,
};
pub use self::websockets::WebSocketsTransport;
#[cfg(test)]
pub(crate) use self::websockets::upgrade_rejection;

use crate::Error;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// A boxed, sendable future.
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;

/// HTTP method of a Nakama REST request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    /// `GET`
    Get,
    /// `POST`
    Post,
    /// `PUT`
    Put,
    /// `DELETE`
    Delete,
}

/// A fully built HTTP request.
///
/// `Debug` redacts `Authorization` header values and prints the body only as
/// its length, because both can carry credentials.
#[derive(Clone)]
pub struct HttpRequest {
    /// HTTP method.
    pub method: HttpMethod,
    /// Absolute URL including the query string.
    pub url: String,
    /// Request headers as name/value pairs.
    pub headers: Vec<(String, String)>,
    /// Optional request body.
    pub body: Option<Vec<u8>>,
    /// Maximum time to wait for the response.
    pub timeout: Duration,
}

impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let headers: Vec<(&str, &str)> = self
            .headers
            .iter()
            .map(|(name, value)| {
                let value = if name.eq_ignore_ascii_case("authorization") {
                    "<redacted>"
                } else {
                    value.as_str()
                };
                (name.as_str(), value)
            })
            .collect();
        let body = self.body.as_ref().map(|b| format!("<{} bytes>", b.len()));
        f.debug_struct("HttpRequest")
            .field("method", &self.method)
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body", &format_args!("{body:?}"))
            .field("timeout", &self.timeout)
            .finish()
    }
}

/// An HTTP response. Non-2xx statuses are returned as-is, not as errors.
///
/// `Debug` prints the body only as its length, because auth responses carry tokens.
#[derive(Clone)]
pub struct HttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Raw response body.
    pub body: Vec<u8>,
}

impl std::fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HttpResponse")
            .field("status", &self.status)
            .field("body", &format_args!("<{} bytes>", self.body.len()))
            .finish()
    }
}

/// Sends HTTP requests. Implemented by [`ReqwestTransport`] and test fakes.
pub trait HttpTransport: Send + Sync + 'static {
    /// Sends `request`. Only timeouts and transport failures are errors.
    /// Implementations must not follow redirects: return a 3xx reply as the
    /// response, like any other status.
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_authorization_and_body() {
        let req = HttpRequest {
            method: HttpMethod::Post,
            url: "http://host/v2/account".into(),
            headers: vec![
                ("Authorization".into(), "Bearer secret-token".into()),
                ("x-test".into(), "1".into()),
            ],
            body: Some(br#"{"password":"hunter2"}"#.to_vec()),
            timeout: Duration::from_secs(1),
        };
        let text = format!("{req:?}");
        assert!(!text.contains("secret-token"), "{text}");
        assert!(!text.contains("hunter2"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
        assert!(text.contains("http://host/v2/account"), "{text}");
        assert!(text.contains("x-test"), "{text}");
    }

    #[test]
    fn response_debug_redacts_body() {
        let resp = HttpResponse {
            status: 200,
            body: br#"{"token":"secret-token","refresh_token":"secret-refresh"}"#.to_vec(),
        };
        let text = format!("{resp:?}");
        assert!(!text.contains("secret-token"), "{text}");
        assert!(!text.contains("secret-refresh"), "{text}");
        assert!(text.contains("200"), "{text}");
    }
}
