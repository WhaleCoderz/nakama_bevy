//! The REST client: construction, shared state and the endpoint pipeline.

mod account;
mod auth;
mod auth_social;
mod chat;
mod event;
mod friend;
mod group;
mod group_members;
mod group_state;
mod leaderboard;
mod link;
mod match_list;
mod notification;
mod party;
mod purchase;
mod query;
mod refresh;
mod request;
mod rpc;
mod storage;
mod subscription;
mod tournament;

pub use auth::AuthOptions;
pub use auth_social::{FacebookImport, GameCenterCredentials};
pub use group_state::GroupMemberState;
pub(crate) use refresh::with_bearer;
pub use rpc::HttpKey;
pub use storage::{StoragePermissionRead, StoragePermissionWrite};

use crate::runtime::Runtime;
use crate::transport::{HttpTransport, ReqwestTransport, SocketTransport, WebSocketsTransport};
use crate::{ClientConfig, Error, Session, Socket, SocketConfig};
use std::future::Future;
use std::sync::Arc;
use tokio::sync::broadcast;

/// Capacity of the [`Client::session_refreshed`] channel.
const SESSION_REFRESHED_CAPACITY: usize = 16;

/// State shared by every clone of a [`Client`] and by its in-flight requests.
pub(crate) struct Inner {
    pub(crate) config: ClientConfig,
    pub(crate) transport: Arc<dyn HttpTransport>,
    pub(crate) session_refreshed: broadcast::Sender<Session>,
}

/// A Nakama REST client. Cheap to clone; clones share the transport and runtime.
///
/// Every endpoint returns a `Send + 'static` future that runs on any executor
/// (tokio, Bevy's task pools, `futures::executor::block_on`): the request
/// itself runs on the caller's tokio runtime if the client was built inside a
/// multi-thread one, or otherwise on a small runtime the client owns. A
/// borrowed multi-thread runtime ties the client to that runtime's lifetime:
/// once it shuts down, calls return [`Error::Internal`]. A request is sent
/// when its future is first polled and then runs to completion even if the
/// future is dropped.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
    runtime: Runtime,
}

impl Client {
    /// Builds a client over HTTP(S) with this crate's default TLS setup.
    pub fn new(config: ClientConfig) -> Result<Client, Error> {
        let transport = ReqwestTransport::with_default_tls()?;
        Ok(Self::with_transport(config, Arc::new(transport)))
    }

    /// Builds a client that sends its requests through `transport`.
    ///
    /// # Panics
    ///
    /// Panics if there is no current tokio runtime and the OS cannot start
    /// the client's own runtime thread.
    pub fn with_transport(config: ClientConfig, transport: Arc<dyn HttpTransport>) -> Client {
        let (session_refreshed, _) = broadcast::channel(SESSION_REFRESHED_CAPACITY);
        let inner = Inner {
            config,
            transport,
            session_refreshed,
        };
        Client {
            inner: Arc::new(inner),
            runtime: Runtime::new(),
        }
    }

    /// The configuration this client was built with.
    pub fn config(&self) -> &ClientConfig {
        &self.inner.config
    }

    /// Subscribes to sessions refreshed by this client, so the game can store
    /// the new tokens. Holds up to 16 unread sessions; a slower receiver gets
    /// `RecvError::Lagged` and then the newest ones.
    pub fn session_refreshed(&self) -> broadcast::Receiver<Session> {
        self.inner.session_refreshed.subscribe()
    }

    /// Creates a realtime socket that connects with `tokio-websockets`. It
    /// shares this client's server address, session refresh and runtime; it
    /// does not connect until [`Socket::connect`].
    ///
    /// nakama-cpp: `createRtClient`.
    pub fn create_socket(&self, config: SocketConfig) -> Socket {
        self.create_socket_with_transport(config, Arc::new(WebSocketsTransport))
    }

    /// Like [`Client::create_socket`], with a custom WebSocket transport.
    ///
    /// nakama-cpp: `createRtClient(transport)`.
    pub fn create_socket_with_transport(
        &self,
        config: SocketConfig,
        transport: Arc<dyn SocketTransport>,
    ) -> Socket {
        Socket::new(
            Arc::clone(&self.inner),
            self.runtime.clone(),
            config,
            transport,
        )
    }

    /// The endpoint pipeline: when polled, runs `body` on the client's
    /// runtime. The future holds no borrow of `self`, so it is `'static`.
    fn run<T, F, Fut>(
        &self,
        body: F,
    ) -> impl Future<Output = Result<T, Error>> + Send + use<T, F, Fut>
    where
        T: Send + 'static,
        F: FnOnce(Arc<Inner>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, Error>> + Send + 'static,
    {
        let inner = Arc::clone(&self.inner);
        let runtime = self.runtime.clone();
        async move { runtime.spawn(body(inner)).await? }
    }
}

#[cfg(test)]
pub(crate) mod fixtures {
    //! Helpers shared by the client's unit tests.

    use super::Client;
    use crate::session::now_unix;
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::{HttpMethod, HttpRequest, HttpResponse};
    use crate::{ClientConfig, Session};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use url::Url;

    /// Unix time far enough ahead that test tokens never expire.
    pub(crate) const FAR_FUTURE: i64 = 4_000_000_000;

    /// Path of the session refresh route.
    pub(crate) const REFRESH_PATH: &str = "/v2/account/session/refresh";

    /// Lifetime of the tokens in [`refresh_response`], in seconds.
    const FRESH_LIFETIME: i64 = 3600;

    /// A session whose token expires in `exp_in` seconds and refresh token in
    /// `refresh_exp_in` seconds (both relative to the real clock).
    pub(crate) fn session_expiring_in(exp_in: i64, refresh_exp_in: i64) -> Session {
        let token = fake_jwt("user-1", "bob", now_unix() + exp_in, &[]);
        let refresh = fake_jwt("user-1", "bob", now_unix() + refresh_exp_in, &[]);
        Session::restore(&token, &refresh).unwrap()
    }

    /// A refresh response whose tokens differ on every call, as the clock
    /// barely moves between refreshes in a test.
    pub(crate) fn refresh_response() -> serde_json::Value {
        static NONCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst).to_string();
        let vars = [("nonce", nonce.as_str())];
        let expires = now_unix() + FRESH_LIFETIME;
        serde_json::json!({
            "created": true,
            "token": fake_jwt("user-1", "bob", expires, &vars),
            "refresh_token": fake_jwt("user-1", "bob", expires + FRESH_LIFETIME, &vars),
        })
    }

    /// The URL path of `request`, without the query.
    pub(crate) fn path(request: &HttpRequest) -> String {
        Url::parse(&request.url).unwrap().path().to_owned()
    }

    /// The URL paths of the requests `fake` received, in order.
    pub(crate) fn paths(fake: &FakeHttpTransport) -> Vec<String> {
        fake.requests().iter().map(path).collect()
    }

    /// A client with the default config, backed by `fake`.
    pub(crate) fn client(fake: &Arc<FakeHttpTransport>) -> Client {
        Client::with_transport(ClientConfig::default(), fake.clone())
    }

    /// A 200 `api.Session` response for `user_id`.
    pub(crate) fn session_response(user_id: &str) -> HttpResponse {
        json_response(
            200,
            serde_json::json!({
                "created": true,
                "token": fake_jwt(user_id, "bob", FAR_FUTURE, &[]),
                "refresh_token": fake_jwt(user_id, "bob", FAR_FUTURE + 1, &[]),
            }),
        )
    }

    /// The value of header `name` (case-insensitive), if present.
    pub(crate) fn header<'a>(request: &'a HttpRequest, name: &str) -> Option<&'a str> {
        request
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// Asserts a POST to `path` with exactly the query pairs `query`, the
    /// `Authorization` header `auth` and the JSON `body`.
    pub(crate) fn assert_request(
        request: &HttpRequest,
        path: &str,
        query: &[(&str, &str)],
        auth: &str,
        body: serde_json::Value,
    ) {
        let url = Url::parse(&request.url).unwrap();
        let expected: Vec<_> = query
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(url.path(), path);
        assert_eq!(url.query_pairs().into_owned().collect::<Vec<_>>(), expected);
        assert_eq!(header(request, "Authorization"), Some(auth));
        assert_eq!(json_body(request), body);
    }

    /// The request body parsed as JSON.
    pub(crate) fn json_body(request: &HttpRequest) -> serde_json::Value {
        serde_json::from_slice(request.body.as_deref().expect("request has a body")).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::session_response;
    use super::*;
    use crate::testing::{FakeHttpTransport, json_response};
    use std::time::{Duration, Instant};

    #[test]
    fn works_without_tokio() {
        let fake = FakeHttpTransport::new(|_| json_response(200, serde_json::json!({})));
        let client = Client::with_transport(ClientConfig::default(), fake);
        assert_eq!(futures::executor::block_on(client.healthcheck()), Ok(()));
    }

    /// A current-thread runtime only runs tasks inside its own `block_on`, so
    /// a client built in one must not depend on it.
    #[test]
    fn works_when_built_inside_an_idle_current_thread_runtime() {
        let ambient = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let fake = FakeHttpTransport::new(|_| json_response(200, serde_json::json!({})));
        let client =
            ambient.block_on(async { Client::with_transport(ClientConfig::default(), fake) });

        // This thread now runs synchronous code and never drives `ambient`.
        let (done, result) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = done.send(futures::executor::block_on(client.healthcheck()));
        });
        let result = result.recv_timeout(Duration::from_secs(5));
        assert_eq!(result, Ok(Ok(())), "the request never completed");
    }

    #[test]
    fn drop_client_with_request_in_flight() {
        let fake = FakeHttpTransport::new(|_| session_response("user-1"))
            .with_delay(Duration::from_millis(500));
        let client = Client::with_transport(ClientConfig::default(), fake.clone());
        let request = client.authenticate_device("device-0001", AuthOptions::default());
        let waiter = std::thread::spawn(move || futures::executor::block_on(request));

        let deadline = Instant::now() + Duration::from_secs(5);
        while fake.requests().is_empty() {
            assert!(
                Instant::now() < deadline,
                "request never reached the transport"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(client);

        let result = waiter.join().expect("awaiting the request must not panic");
        assert!(
            matches!(result, Ok(_) | Err(Error::Internal(_))),
            "got {result:?}"
        );
    }
}
