//! Test helpers: a fake HTTP transport and JWT/response builders.
//!
//! Available with the `test-util` feature.

use crate::Error;
use crate::transport::{BoxFuture, HttpRequest, HttpResponse, HttpTransport};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Handler = dyn Fn(&HttpRequest) -> HttpResponse + Send + Sync + 'static;

/// An in-memory [`HttpTransport`] that records requests and answers with a handler.
pub struct FakeHttpTransport {
    handler: Box<Handler>,
    delay: Duration,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeHttpTransport {
    /// Creates a fake that answers every request with `handler`.
    pub fn new(
        handler: impl Fn(&HttpRequest) -> HttpResponse + Send + Sync + 'static,
    ) -> Arc<FakeHttpTransport> {
        Arc::new(FakeHttpTransport {
            handler: Box::new(handler),
            delay: Duration::ZERO,
            requests: Mutex::new(Vec::new()),
        })
    }

    /// Returns a fake that waits `delay` before answering. Works on any
    /// executor, not only tokio.
    ///
    /// # Panics
    ///
    /// Panics if the fake is already shared, so call it right after [`Self::new`].
    pub fn with_delay(self: Arc<Self>, delay: Duration) -> Arc<Self> {
        let mut fake = Arc::try_unwrap(self)
            .unwrap_or_else(|_| panic!("with_delay must be called before the fake is shared"));
        fake.delay = delay;
        Arc::new(fake)
    }

    /// Requests received so far, in order.
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests
            .lock()
            .expect("requests lock poisoned")
            .clone()
    }
}

impl HttpTransport for FakeHttpTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>> {
        let response = (self.handler)(&request);
        self.requests
            .lock()
            .expect("requests lock poisoned")
            .push(request);
        let delay = self.delay;
        Box::pin(async move {
            if !delay.is_zero() {
                futures_timer::Delay::new(delay).await;
            }
            Ok(response)
        })
    }
}

/// Builds a JSON [`HttpResponse`] with the given status.
pub fn json_response(status: u16, body: serde_json::Value) -> HttpResponse {
    HttpResponse {
        status,
        body: body.to_string().into_bytes(),
    }
}

/// Builds an unsigned `header.payload.signature` JWT with the claims Nakama
/// sets: `uid`, `usn`, `exp` and `vrs`.
pub fn fake_jwt(user_id: &str, username: &str, exp_unix: i64, vars: &[(&str, &str)]) -> String {
    let encode = |value: serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let vrs: serde_json::Map<String, serde_json::Value> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), serde_json::Value::from(*v)))
        .collect();
    let header = encode(serde_json::json!({ "alg": "HS256", "typ": "JWT" }));
    let payload = encode(serde_json::json!({
        "uid": user_id, "usn": username, "exp": exp_unix, "vrs": vrs,
    }));
    format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode("signature"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::HttpMethod;

    fn get(url: &str) -> HttpRequest {
        HttpRequest {
            method: HttpMethod::Get,
            url: url.into(),
            headers: vec![],
            body: None,
            timeout: Duration::from_secs(1),
        }
    }

    #[test]
    fn fake_jwt_encodes_claims() {
        let jwt = fake_jwt("u1", "bob", 1234, &[("k", "v")]);
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let payload = URL_SAFE_NO_PAD.decode(parts[1]).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(claims["uid"], "u1");
        assert_eq!(claims["usn"], "bob");
        assert_eq!(claims["exp"], 1234);
        assert_eq!(claims["vrs"]["k"], "v");
    }

    #[test]
    fn fake_transport_records_requests_and_answers() {
        let fake = FakeHttpTransport::new(|_| json_response(201, serde_json::json!({"a": 1})));
        let response = futures_executor_block_on(fake.send(get("http://x/y")));
        let response = response.unwrap();
        assert_eq!(response.status, 201);
        assert_eq!(response.body, br#"{"a":1}"#);
        assert_eq!(fake.requests()[0].url, "http://x/y");
    }

    #[tokio::test]
    async fn fake_transport_delays_response() {
        let fake = FakeHttpTransport::new(|_| json_response(200, serde_json::json!({})))
            .with_delay(Duration::from_millis(100));
        let started = std::time::Instant::now();
        fake.send(get("http://x")).await.unwrap();
        assert!(started.elapsed() >= Duration::from_millis(100));
    }

    fn futures_executor_block_on<T>(future: BoxFuture<T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }
}
