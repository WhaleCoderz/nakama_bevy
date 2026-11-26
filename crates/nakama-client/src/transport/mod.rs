//! HTTP transport abstraction.

mod reqwest;

pub use self::reqwest::ReqwestTransport;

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
#[derive(Debug, Clone)]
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

/// An HTTP response. Non-2xx statuses are returned as-is, not as errors.
#[derive(Debug, Clone)]
pub struct HttpResponse {
    /// HTTP status code.
    pub status: u16,
    /// Raw response body.
    pub body: Vec<u8>,
}

/// Sends HTTP requests. Implemented by [`ReqwestTransport`] and test fakes.
pub trait HttpTransport: Send + Sync + 'static {
    /// Sends `request`. Only timeouts and transport failures are errors.
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>>;
}
