//! REST RPC: calls a server runtime function with a session or the HTTP key.

use super::Client;
use super::refresh::rpc_call_at;
use super::request::{call_at, expand_path, path_segments};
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
#[derive(Clone)]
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

/// The RPC route's path for `id`, which may hold `/` but no empty or dot
/// segment.
fn rpc_path(id: &str) -> Result<String, Error> {
    expand_path(routes::RPC_FUNC.path, &[("id", path_segments("id", id)?)])
}

impl Client {
    /// Calls the server RPC function `id` as the session's user.
    ///
    /// `payload` is a string the function receives as is, usually JSON. The
    /// client sends it as a JSON string literal, which is what Nakama's REST
    /// gateway expects; `None` sends no body. The reply's `payload` is
    /// whatever the function returned.
    ///
    /// `id` is percent-encoded into the path and may contain `/`. An empty
    /// `id`, or one with an empty, `.` or `..` segment between slashes, gets
    /// [`Error::InvalidArgument`] without a request. Nakama looks the
    /// function up by the lower-cased id (from the 3.42 source,
    /// `server/api_rpc.go:128`), so `ClientRpc.Echo` and `clientrpc.echo`
    /// call the same function.
    ///
    /// Pinned against Nakama 3.42:
    /// - `None` reaches the function as an empty payload, and the test
    ///   server's echo returns `""`.
    /// - Any string round-trips byte for byte, quotes, backslashes and
    ///   non-ASCII text included.
    /// - A function that fails gets its own status: the test server's error
    ///   function returns 500 `Internal` with the function's message.
    /// - An unknown `id` gets 404 `NotFound` `RPC function not found`.
    /// - A function that fails with `Unauthenticated` (code 16) gets 401,
    ///   since Nakama maps the function's code to the HTTP status
    ///   (`server/api_rpc.go:219-223`). That 401 is returned as is. Only
    ///   Nakama's own `Auth token invalid` 401 refreshes the session and
    ///   resends once, so one call never runs the function twice.
    ///
    /// nakama-cpp: `rpc`.
    pub fn rpc(
        &self,
        session: &Session,
        id: &str,
        payload: Option<&str>,
    ) -> impl Future<Output = Result<api::Rpc, Error>> + Send + use<> {
        let session = session.clone();
        let path = rpc_path(id);
        let body = payload.map(str::to_owned);
        self.run(move |inner| async move {
            // The generated route stays Bearer for the session method.
            rpc_call_at(&inner, &routes::RPC_FUNC, &path?, body.as_ref(), &session).await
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
    /// Nakama passes the request headers, `Authorization` included, to the
    /// function (from the 3.42 source, `server/api_rpc.go:207-214`), so the
    /// function receives the key.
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
        let path = rpc_path(id);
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
    use crate::client::fixtures::{
        FAR_FUTURE, REFRESH_PATH, client, header, json_body, path, paths, refresh_response,
    };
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
    async fn rpc_ids_with_empty_or_dot_segments_are_rejected_without_a_request() {
        let fake = echo();
        let client = client(&fake);
        let key = HttpKey::new("k");

        for id in ["", "/f", "f/", "a//b", ".", "..", "a/./b", "a/../b"] {
            let with_session = client.rpc(&session(), id, None).await;
            let with_key = client.rpc_with_http_key(&key, id, None).await;
            assert!(
                matches!(with_session, Err(Error::InvalidArgument(_))),
                "{id:?}: {with_session:?}"
            );
            assert!(
                matches!(with_key, Err(Error::InvalidArgument(_))),
                "{id:?}: {with_key:?}"
            );
        }
        assert!(fake.requests().is_empty());

        for id in ["a/b", "a.b", "..."] {
            client.rpc(&session(), id, None).await.unwrap();
        }
        assert_eq!(fake.requests().len(), 3);
    }

    #[tokio::test]
    async fn rpc_resends_once_after_the_server_rejects_the_token() {
        let rpc_calls = std::sync::atomic::AtomicUsize::new(0);
        let fake = FakeHttpTransport::new(move |request| {
            if path(request) == REFRESH_PATH {
                return json_response(200, refresh_response());
            }
            let n = rpc_calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 0 {
                json_response(401, json!({"code": 16, "message": "Auth token invalid"}))
            } else {
                json_response(200, json!({"payload": "ok"}))
            }
        });

        let rpc = client(&fake).rpc(&session(), "f", None).await.unwrap();

        assert_eq!(rpc.payload, "ok");
        assert_eq!(paths(&fake), ["/v2/rpc/f", REFRESH_PATH, "/v2/rpc/f"]);
    }

    #[tokio::test]
    async fn rpc_returns_a_function_401_without_resending() {
        let body = json!({"code": 16, "message": "not allowed"});
        let fake = FakeHttpTransport::new(move |_| json_response(401, body.clone()));

        let err = client(&fake).rpc(&session(), "f", None).await.unwrap_err();

        assert!(matches!(err, Error::Api { status: 401, .. }), "{err:?}");
        assert_eq!(fake.requests().len(), 1);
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
        let sent = format!("{:?}", fake.requests()[0]);
        assert!(!sent.contains("s3cret"), "{sent}");
        assert!(!sent.contains("czNjcmV0Og=="), "{sent}");
        assert!(sent.contains("<redacted>"), "{sent}");
    }
}
