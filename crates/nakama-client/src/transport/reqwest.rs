//! [`HttpTransport`] backed by `reqwest` with rustls.

use super::{BoxFuture, HttpMethod, HttpRequest, HttpResponse, HttpTransport};
use crate::Error;

/// Production transport using `reqwest` with a preconfigured rustls config.
/// It does not follow redirects: a 3xx reply is returned as the response.
#[derive(Debug, Clone)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl ReqwestTransport {
    /// Builds a transport that uses `tls` for HTTPS connections.
    pub fn new(tls: rustls::ClientConfig) -> Result<Self, Error> {
        let client = reqwest::Client::builder()
            .use_preconfigured_tls(tls)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| Error::Transport(e.to_string()))?;
        Ok(Self { client })
    }

    /// Builds a transport with this crate's default TLS setup (bundled roots,
    /// or the platform verifier with the `platform-verifier` feature).
    pub fn with_default_tls() -> Result<Self, Error> {
        Self::new(crate::tls::client_config()?)
    }
}

fn map_error(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else {
        Error::Transport(error.to_string())
    }
}

impl HttpTransport for ReqwestTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>> {
        let method = match request.method {
            HttpMethod::Get => reqwest::Method::GET,
            HttpMethod::Post => reqwest::Method::POST,
            HttpMethod::Put => reqwest::Method::PUT,
            HttpMethod::Delete => reqwest::Method::DELETE,
        };
        let mut builder = self
            .client
            .request(method, request.url)
            .timeout(request.timeout);
        for (name, value) in request.headers {
            builder = builder.header(name, value);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        Box::pin(async move {
            let response = builder.send().await.map_err(map_error)?;
            let status = response.status().as_u16();
            let body = response.bytes().await.map_err(map_error)?.to_vec();
            Ok(HttpResponse { status, body })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use wiremock::matchers::{body_bytes, header, method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn transport() -> ReqwestTransport {
        ReqwestTransport::with_default_tls().unwrap()
    }

    fn request(method: HttpMethod, url: String, timeout: Duration) -> HttpRequest {
        HttpRequest {
            method,
            url,
            headers: vec![("x-test".into(), "1".into())],
            body: Some(b"payload".to_vec()),
            timeout,
        }
    }

    #[tokio::test]
    async fn reqwest_transport_returns_status_and_body() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/x"))
            .and(header("x-test", "1"))
            .and(body_bytes(b"payload".to_vec()))
            .respond_with(ResponseTemplate::new(418).set_body_bytes(b"hi".to_vec()))
            .expect(1)
            .mount(&server)
            .await;

        let url = format!("{}/x", server.uri());
        let req = request(HttpMethod::Post, url, Duration::from_secs(5));
        let resp = transport().send(req).await.unwrap();

        assert_eq!(resp.status, 418);
        assert_eq!(resp.body, b"hi");
    }

    #[tokio::test]
    async fn reqwest_transport_times_out() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(2)))
            .mount(&server)
            .await;

        let started = Instant::now();
        let url = format!("{}/x", server.uri());
        let req = request(HttpMethod::Post, url, Duration::from_millis(100));
        let err = transport().send(req).await.unwrap_err();

        assert!(matches!(err, Error::Timeout), "got {err:?}");
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[tokio::test]
    async fn reqwest_transport_connection_refused() {
        let url = "http://127.0.0.1:1/".to_string();
        let req = request(HttpMethod::Get, url, Duration::from_secs(5));
        let err = transport().send(req).await.unwrap_err();
        assert!(matches!(err, Error::Transport(_)), "got {err:?}");
    }

    #[tokio::test]
    async fn reqwest_transport_does_not_follow_redirects() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/from"))
            .respond_with(
                ResponseTemplate::new(301)
                    .insert_header("Location", format!("{}/to", server.uri())),
            )
            .expect(1)
            .mount(&server)
            .await;
        Mock::given(path("/to"))
            .respond_with(ResponseTemplate::new(200))
            .expect(0)
            .mount(&server)
            .await;

        let url = format!("{}/from", server.uri());
        let req = request(HttpMethod::Post, url, Duration::from_secs(5));
        let resp = transport().send(req).await.unwrap();

        assert_eq!(resp.status, 301);
    }
}
