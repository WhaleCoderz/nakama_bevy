//! REST RPC: calls a server runtime function with a session or the HTTP key.

use super::Client;
use super::refresh::bearer_call_at;
use super::request::{call_at, expand_path};
use crate::routes::{self, Route, RouteAuth};
use crate::{Error, Session, api};
use std::future::Future;

/// The server's HTTP key, which authorises [`Client::rpc_with_http_key`].
///
/// The key is a server secret. Use it only from dedicated servers and tools,
/// and never ship it in a game client: anyone who holds it can call every
/// RPC function with no user session. It travels only in the `Authorization`
/// header (HTTP Basic), never in the URL, and its `Debug` output is
/// redacted. `HttpKey` has no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpKey(String);

impl HttpKey {
    /// Wraps the server's `runtime.http_key` setting.
    pub fn new(key: impl Into<String>) -> Self {
        HttpKey(key.into())
    }

    /// The raw key, for the request layer only.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for HttpKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HttpKey(<redacted>)")
    }
}

impl Client {
    /// Calls the server RPC function `id` as the session's user.
    ///
    /// `payload` is a string the function receives as is, usually JSON. The
    /// client sends it as a JSON string literal, which is what Nakama's REST
    /// gateway expects; `None` sends no body. The reply's `payload` is
    /// whatever the function returned. `id` is percent-encoded into the path.
    ///
    /// Pinned against Nakama 3.42:
    /// - `None` reaches the function as an empty payload, and the test
    ///   server's echo returns `""`.
    /// - Any string round-trips byte for byte, quotes, backslashes and
    ///   non-ASCII text included.
    /// - A function that fails gets its own status: the test server's error
    ///   function returns 500 `Internal` with the function's message.
    /// - An unknown `id` gets 404 `NotFound` `RPC function not found`.
    ///
    /// nakama-cpp: `rpc`.
    pub fn rpc(
        &self,
        session: &Session,
        id: &str,
        payload: Option<&str>,
    ) -> impl Future<Output = Result<api::Rpc, Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(routes::RPC_FUNC.path, &[("id", id)]);
        let body = payload.map(str::to_owned);
        self.run(move |inner| async move {
            // The generated route stays Bearer for the session method.
            bearer_call_at(
                &inner,
                &routes::RPC_FUNC,
                &path?,
                &[],
                body.as_ref(),
                &session,
            )
            .await
        })
    }

    /// Calls the server RPC function `id` with the server's HTTP key instead
    /// of a session.
    ///
    /// The key is a server secret: use this from dedicated servers and tools
    /// only, and never ship the key in a game client. It is sent as HTTP
    /// Basic in the `Authorization` header, never as the `http_key` query
    /// parameter, so it stays out of URLs, logs and error text. The call has
    /// no session, so it never refreshes and never resends.
    ///
    /// `payload` and `id` behave as in [`Client::rpc`]. The test server sets
    /// no `runtime.http_key`, so it accepts the default `defaulthttpkey`.
    /// A wrong key and the empty key (`HttpKey::new("")`) both get 401
    /// `Unauthenticated` `HTTP key invalid`.
    ///
    /// nakama-cpp: `rpc` with an HTTP key.
    pub fn rpc_with_http_key(
        &self,
        http_key: &HttpKey,
        id: &str,
        payload: Option<&str>,
    ) -> impl Future<Output = Result<api::Rpc, Error>> + Send + use<> {
        let key = http_key.clone();
        let path = expand_path(routes::RPC_FUNC.path, &[("id", id)]);
        let body = payload.map(str::to_owned);
        self.run(move |inner| async move {
            // The key method picks its auth at call time; the generated route is Bearer.
            let route = Route {
                auth: RouteAuth::HttpKey,
                ..routes::RPC_FUNC
            };
            call_at(
                &inner,
                &route,
                &path?,
                &[],
                body.as_ref(),
                Some(key.expose()),
            )
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::HttpKey;
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use crate::{Error, GrpcCode, Session};
    use serde_json::json;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    fn echo() -> std::sync::Arc<FakeHttpTransport> {
        let reply = json!({"payload": "{\"a\":1}"});
        FakeHttpTransport::new(move |_| json_response(200, reply.clone()))
    }

    #[tokio::test]
    async fn rpc_posts_payload_as_json_string() {
        let fake = echo();
        let session = session();

        let rpc = client(&fake)
            .rpc(&session, "clientrpc.rpc", Some("{\"a\":1}"))
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Post);
        assert!(
            request.url.ends_with("/v2/rpc/clientrpc.rpc"),
            "{}",
            request.url
        );
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(json_body(request), json!("{\"a\":1}"));
        assert_eq!(rpc.payload, "{\"a\":1}");
    }

    #[tokio::test]
    async fn rpc_encodes_the_id() {
        let fake = echo();

        client(&fake)
            .rpc(&session(), "my rpc/x", None)
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/rpc/my%20rpc%2Fx"), "{url}");
    }

    #[tokio::test]
    async fn rpc_sends_no_body_for_none() {
        let fake = echo();

        client(&fake).rpc(&session(), "f", None).await.unwrap();

        assert_eq!(fake.requests()[0].body, None);
    }

    #[tokio::test]
    async fn rpc_with_http_key_uses_basic_auth() {
        let fake = echo();
        let key = HttpKey::new("defaulthttpkey");

        client(&fake)
            .rpc_with_http_key(&key, "clientrpc.rpc", Some("{}"))
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(
            header(request, "Authorization"),
            Some("Basic ZGVmYXVsdGh0dHBrZXk6")
        );
        assert!(!request.url.contains("http_key"), "{}", request.url);
        assert!(!request.url.contains("defaulthttpkey"), "{}", request.url);
        assert_eq!(json_body(request), json!("{}"));
    }

    #[tokio::test]
    async fn rpc_with_http_key_never_resends() {
        let body = json!({"error": "HTTP key invalid", "message": "HTTP key invalid", "code": 16});
        let fake = FakeHttpTransport::new(move |_| json_response(401, body.clone()));

        let err = client(&fake)
            .rpc_with_http_key(&HttpKey::new("wrong"), "f", None)
            .await
            .unwrap_err();

        assert!(
            matches!(
                err,
                Error::Api {
                    status: 401,
                    code: GrpcCode::Unauthenticated,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(fake.requests().len(), 1);
    }

    #[tokio::test]
    async fn http_key_stays_out_of_debug() {
        let fake = echo();
        let key = HttpKey::new("s3cret");

        client(&fake)
            .rpc_with_http_key(&key, "f", None)
            .await
            .unwrap();

        assert_eq!(format!("{key:?}"), "HttpKey(<redacted>)");
        assert!(!format!("{:?}", fake.requests()[0]).contains("s3cret"));
    }
}
