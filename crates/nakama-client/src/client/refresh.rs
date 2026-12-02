//! Session refresh: the shared refresh call and the bearer-call wrapper that
//! refreshes automatically (single-flight, with one retry after a 401).

use super::Inner;
use super::request::{call, call_at, call_unit, call_unit_at};
use crate::routes::Route;
use crate::session::now_unix;
use crate::{Error, Session, SessionData, api, routes};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;

/// Refreshes `session` in place and broadcasts it on `session_refreshed`.
///
/// The new snapshot comes from the server's response, except `created`,
/// which keeps describing how the session began.
pub(super) async fn refresh(
    inner: &Inner,
    session: &Session,
    vars: HashMap<String, String>,
) -> Result<(), Error> {
    let body = api::SessionRefreshRequest {
        token: session.refresh_token(),
        vars,
    };
    let response: api::Session =
        call(inner, &routes::SESSION_REFRESH, &[], Some(&body), None).await?;
    let fresh = Session::from_api(response)?;
    session.replace(SessionData {
        created: session.created(),
        ..SessionData::clone(&fresh.data())
    });
    // An error only means nobody is subscribed, which is fine.
    let _ = inner.session_refreshed.send(session.clone());
    Ok(())
}

/// Calls a bearer endpoint with the session token, refreshing the session
/// first when the token is about to expire and once more after a 401.
///
/// With `auto_refresh` off, this is a plain call with the current token.
pub(crate) async fn bearer_call<B: Serialize, T: DeserializeOwned>(
    inner: &Inner,
    route: &Route,
    query: &[(&str, String)],
    body: Option<&B>,
    session: &Session,
) -> Result<T, Error> {
    bearer_call_at(inner, route, route.path, query, body, session).await
}

/// Like [`bearer_call`], with `path` (from `expand_path`) in place of the
/// route's, for routes with path parameters.
pub(crate) async fn bearer_call_at<B: Serialize, T: DeserializeOwned>(
    inner: &Inner,
    route: &Route,
    path: &str,
    query: &[(&str, String)],
    body: Option<&B>,
    session: &Session,
) -> Result<T, Error> {
    with_bearer(
        inner,
        session,
        |_| true,
        |data| async move { call_at(inner, route, path, query, body, Some(&data.token)).await },
    )
    .await
}

/// Nakama's own 401 message for a bad or expired token on a route that runs
/// runtime code: the RPC route (3.42 `server/api_rpc.go:37`) and the generic
/// IAP routes, which answer a bad token with the same text (3.42
/// `server/api.go:472-477`).
const RPC_TOKEN_REJECTED: &str = "Auth token invalid";

/// Like [`bearer_call_at`], for routes that run runtime code (RPC functions
/// and the generic IAP routes, whose providers are registered by runtime
/// code): that code can fail with `Unauthenticated` itself, which Nakama also
/// sends as a 401, so only the server's own token rejection refreshes and
/// resends.
pub(crate) async fn rpc_call_at<B: Serialize, T: DeserializeOwned>(
    inner: &Inner,
    route: &Route,
    path: &str,
    body: Option<&B>,
    session: &Session,
) -> Result<T, Error> {
    let rejected = |message: &str| message == RPC_TOKEN_REJECTED;
    with_bearer(inner, session, rejected, |data| async move {
        call_at(inner, route, path, &[], body, Some(&data.token)).await
    })
    .await
}

/// Like [`bearer_call`], for endpoints whose response body carries nothing.
pub(crate) async fn bearer_call_unit<B: Serialize>(
    inner: &Inner,
    route: &Route,
    query: &[(&str, String)],
    body: Option<&B>,
    session: &Session,
) -> Result<(), Error> {
    bearer_call_unit_at(inner, route, route.path, query, body, session).await
}

/// Like [`bearer_call_unit`], with `path` (from `expand_path`) in place of the
/// route's, for routes with path parameters.
pub(crate) async fn bearer_call_unit_at<B: Serialize>(
    inner: &Inner,
    route: &Route,
    path: &str,
    query: &[(&str, String)],
    body: Option<&B>,
    session: &Session,
) -> Result<(), Error> {
    with_bearer(inner, session, |_| true, |data| async move {
        call_unit_at(inner, route, path, query, body, Some(&data.token)).await
    })
    .await
}

/// Like [`bearer_call_unit`], for routes that verify a third-party
/// credential: link, unlink and the friend imports. Nakama rejects a bad
/// credential with a 401, as it does a bad session, so a 401 is returned as
/// is: resending would verify the credential twice and rotate the session's
/// tokens. A token about to expire is still refreshed first.
pub(crate) async fn credential_call_unit<B: Serialize>(
    inner: &Inner,
    route: &Route,
    query: &[(&str, String)],
    body: Option<&B>,
    session: &Session,
) -> Result<(), Error> {
    with_bearer(
        inner,
        session,
        |_| false,
        |data| async move { call_unit(inner, route, query, body, Some(&data.token)).await },
    )
    .await
}

/// Runs `send` with a snapshot of the session, whose token goes in the
/// `Authorization` header: refresh first when expiring and, with
/// `retry_on_401` (called with the 401's message) returning true, refresh and
/// resend once after a 401 with the new snapshot. With `auto_refresh` off,
/// `send` runs once.
pub(super) async fn with_bearer<T, F, Fut>(
    inner: &Inner,
    session: &Session,
    retry_on_401: fn(&str) -> bool,
    send: F,
) -> Result<T, Error>
where
    F: Fn(Arc<SessionData>) -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    if !inner.config.auto_refresh {
        return send(session.data()).await;
    }
    let refreshed = ensure_fresh(inner, session).await?;
    let sent = session.data();
    match send(Arc::clone(&sent)).await {
        Err(Error::Api {
            status: 401,
            ref message,
            ..
        }) if retry_on_401(message) && !refreshed && has_refresh_token(session) => {
            refresh_if_token_unchanged(inner, session, &sent.token).await?;
            send(session.data()).await
        }
        result => result,
    }
}

/// Refreshes `session` before a socket connects with it, as a bearer call
/// would. A no-op with `auto_refresh` off.
pub(crate) async fn ensure_session_fresh(inner: &Inner, session: &Session) -> Result<(), Error> {
    if inner.config.auto_refresh {
        ensure_fresh(inner, session).await?;
    }
    Ok(())
}

/// Without a refresh token there is nothing to refresh with.
fn has_refresh_token(session: &Session) -> bool {
    !session.refresh_token().is_empty()
}

/// Refreshes when the token is within the threshold of expiring. Returns
/// whether this call sent a refresh request.
async fn ensure_fresh(inner: &Inner, session: &Session) -> Result<bool, Error> {
    let threshold = inner.config.auto_refresh_threshold;
    if !session.expires_within(threshold, now_unix()) {
        return Ok(false);
    }
    if !has_refresh_token(session) {
        return Ok(false);
    }
    if session.is_refresh_expired() {
        return Err(Error::SessionExpired);
    }
    let _guard = session.refresh_lock().lock().await;
    // Another caller may have refreshed while this one waited for the lock.
    if !session.expires_within(threshold, now_unix()) {
        return Ok(false);
    }
    refresh(inner, session, HashMap::new()).await?;
    Ok(true)
}

/// Refreshes after a 401 for the token `sent`, unless another caller already
/// replaced it.
async fn refresh_if_token_unchanged(
    inner: &Inner,
    session: &Session,
    sent: &str,
) -> Result<(), Error> {
    if session.is_refresh_expired() {
        return Err(Error::SessionExpired);
    }
    let _guard = session.refresh_lock().lock().await;
    if session.token() != sent {
        return Ok(());
    }
    refresh(inner, session, HashMap::new()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClientConfig;
    use crate::client::Client;
    use crate::client::fixtures::{
        REFRESH_PATH, header, json_body, path, paths, refresh_response, session_expiring_in,
    };
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::{BoxFuture, HttpRequest, HttpResponse, HttpTransport};
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    const ACCOUNT_PATH: &str = "/v2/account";

    /// Answers refreshes with a fresh session and account calls with `account`
    /// (called with the 1-based count of account calls so far).
    fn fake(account: impl Fn(usize) -> u16 + Send + Sync + 'static) -> Arc<FakeHttpTransport> {
        let account_calls = AtomicUsize::new(0);
        FakeHttpTransport::new(move |request| {
            if path(request) == REFRESH_PATH {
                return json_response(200, refresh_response());
            }
            let n = account_calls.fetch_add(1, Ordering::SeqCst) + 1;
            match account(n) {
                200 => json_response(200, json!({"user": {"id": "user-1"}})),
                status => json_response(status, json!({"code": 16, "message": "no"})),
            }
        })
    }

    fn client(fake: &Arc<FakeHttpTransport>) -> Client {
        Client::with_transport(ClientConfig::default(), fake.clone())
    }

    #[tokio::test]
    async fn no_refresh_when_fresh() {
        let fake = fake(|_| 200);
        let session = session_expiring_in(3600, 7200);

        client(&fake).get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [ACCOUNT_PATH]);
    }

    #[tokio::test]
    async fn refresh_before_call_when_expiring() {
        let fake = fake(|_| 200);
        let session = session_expiring_in(5, 7200);
        let old = session.token();

        client(&fake).get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [REFRESH_PATH, ACCOUNT_PATH]);
        assert_ne!(session.token(), old);
        let expected = format!("Bearer {}", session.token());
        let requests = fake.requests();
        assert_eq!(
            header(&requests[1], "Authorization"),
            Some(expected.as_str())
        );
    }

    #[tokio::test]
    async fn sixty_second_tokens_do_not_refresh_every_call() {
        let fake = fake(|_| 200);
        let session = session_expiring_in(60, 7200);
        let client = client(&fake);

        client.get_account(&session).await.unwrap();
        client.get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [ACCOUNT_PATH, ACCOUNT_PATH]);
    }

    #[tokio::test]
    async fn refresh_expired_is_session_expired() {
        let fake = fake(|_| 200);
        let session = session_expiring_in(5, -1);

        let result = client(&fake).get_account(&session).await;

        assert_eq!(result.unwrap_err(), Error::SessionExpired);
        assert!(fake.requests().is_empty());
    }

    #[tokio::test]
    async fn clock_skew_401_refreshes_and_retries_once() {
        let fake = fake(|n| if n == 1 { 401 } else { 200 });
        let session = session_expiring_in(3600, 7200);
        let stale = session.token();

        client(&fake).get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [ACCOUNT_PATH, REFRESH_PATH, ACCOUNT_PATH]);
        let requests = fake.requests();
        let sent = |i: usize| header(&requests[i], "Authorization").map(str::to_owned);
        assert_eq!(sent(0), Some(format!("Bearer {stale}")));
        assert_eq!(sent(2), Some(format!("Bearer {}", session.token())));
        assert_ne!(stale, session.token());
    }

    #[tokio::test]
    async fn persistent_401_does_not_loop() {
        let fake = fake(|_| 401);
        let session = session_expiring_in(3600, 7200);

        let result = client(&fake).get_account(&session).await;

        assert!(
            matches!(result, Err(Error::Api { status: 401, .. })),
            "got {result:?}"
        );
        assert_eq!(paths(&fake), [ACCOUNT_PATH, REFRESH_PATH, ACCOUNT_PATH]);
    }

    #[tokio::test]
    async fn fresh_401_right_after_refresh_is_not_retried() {
        let fake = fake(|_| 401);
        let session = session_expiring_in(5, 7200);

        let result = client(&fake).get_account(&session).await;

        assert!(matches!(result, Err(Error::Api { status: 401, .. })));
        assert_eq!(paths(&fake), [REFRESH_PATH, ACCOUNT_PATH]);
    }

    #[tokio::test]
    async fn failed_refresh_returns_its_error_without_retry() {
        let fake = FakeHttpTransport::new(|_| {
            json_response(401, json!({"code": 16, "message": "revoked"}))
        });
        let session = session_expiring_in(5, 7200);

        let result = client(&fake).get_account(&session).await;

        assert!(matches!(result, Err(Error::Api { status: 401, .. })));
        assert_eq!(paths(&fake), [REFRESH_PATH]);
    }

    #[tokio::test]
    async fn concurrent_calls_refresh_once() {
        let fake = fake(|_| 200).with_delay(Duration::from_millis(100));
        let session = session_expiring_in(5, 7200);
        let client = client(&fake);

        let (a, b, c, d, e) = futures::join!(
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
        );
        for result in [a, b, c, d, e] {
            result.unwrap();
        }

        let refreshes = paths(&fake).iter().filter(|p| *p == REFRESH_PATH).count();
        assert_eq!(refreshes, 1);
        let expected = format!("Bearer {}", session.token());
        let accounts: Vec<_> = fake
            .requests()
            .into_iter()
            .filter(|r| path(r) == ACCOUNT_PATH)
            .collect();
        assert_eq!(accounts.len(), 5);
        for request in &accounts {
            assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        }
    }

    #[tokio::test]
    async fn concurrent_401s_refresh_once() {
        let account_calls = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&account_calls);
        let fake = FakeHttpTransport::new(move |request| {
            if path(request) == REFRESH_PATH {
                return json_response(200, refresh_response());
            }
            // The first three account calls carry the stale token and fail.
            if counter.fetch_add(1, Ordering::SeqCst) < 3 {
                json_response(401, json!({"code": 16, "message": "no"}))
            } else {
                json_response(200, json!({}))
            }
        })
        .with_delay(Duration::from_millis(50));
        let session = session_expiring_in(3600, 7200);
        let client = client(&fake);

        let calls = futures::join!(
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
        );
        calls.0.unwrap();
        calls.1.unwrap();
        calls.2.unwrap();

        let refreshes = paths(&fake).iter().filter(|p| *p == REFRESH_PATH).count();
        assert_eq!(refreshes, 1);
    }

    #[tokio::test]
    async fn auto_refresh_disabled() {
        let fake = fake(|_| 200);
        let config = ClientConfig {
            auto_refresh: false,
            ..ClientConfig::default()
        };
        let client = Client::with_transport(config, fake.clone());
        let session = session_expiring_in(5, 7200);
        let old = session.token();

        client.get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [ACCOUNT_PATH]);
        let expected = format!("Bearer {old}");
        let requests = fake.requests();
        assert_eq!(
            header(&requests[0], "Authorization"),
            Some(expected.as_str())
        );
    }

    #[tokio::test]
    async fn refresh_broadcasts() {
        let fake = fake(|_| 200);
        let client = client(&fake);
        let mut refreshed = client.session_refreshed();
        let session = session_expiring_in(5, 7200);

        client.get_account(&session).await.unwrap();

        assert_eq!(refreshed.try_recv().unwrap().token(), session.token());
    }

    #[tokio::test]
    async fn refresh_preserves_created() {
        // The server's response says `created: true`; the session began as a login.
        let fake = fake(|_| 200);
        let session = session_expiring_in(5, 7200);
        assert!(!session.created());

        client(&fake)
            .session_refresh(&session, HashMap::new())
            .await
            .unwrap();

        assert!(!session.created());
    }

    #[tokio::test]
    async fn automatic_refresh_sends_empty_vars() {
        let fake = fake(|_| 200);
        let session = session_expiring_in(5, 7200);
        let old_refresh = session.refresh_token();

        client(&fake).get_account(&session).await.unwrap();

        assert_eq!(
            json_body(&fake.requests()[0]),
            json!({"token": old_refresh})
        );
    }

    fn session_without_refresh_token(exp_in: i64) -> Session {
        let token = fake_jwt("user-1", "bob", now_unix() + exp_in, &[]);
        Session::restore(&token, "").unwrap()
    }

    #[tokio::test]
    async fn expiring_without_refresh_token_calls_with_current_token() {
        let fake = fake(|_| 200);
        let session = session_without_refresh_token(5);

        client(&fake).get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [ACCOUNT_PATH]);
        let expected = format!("Bearer {}", session.token());
        let requests = fake.requests();
        assert_eq!(
            header(&requests[0], "Authorization"),
            Some(expected.as_str())
        );
    }

    #[tokio::test]
    async fn unauthorized_without_refresh_token_is_returned() {
        let fake = fake(|_| 401);
        let session = session_without_refresh_token(3600);

        let result = client(&fake).get_account(&session).await;

        assert!(
            matches!(result, Err(Error::Api { status: 401, .. })),
            "got {result:?}"
        );
        assert_eq!(paths(&fake), [ACCOUNT_PATH]);
    }

    #[tokio::test]
    async fn unauthorized_with_expired_refresh_token_is_session_expired() {
        let fake = fake(|_| 401);
        let session = session_expiring_in(3600, -1);

        let result = client(&fake).get_account(&session).await;

        assert_eq!(result.unwrap_err(), Error::SessionExpired);
        assert_eq!(paths(&fake), [ACCOUNT_PATH]);
    }

    #[tokio::test]
    async fn unauthorized_then_rejected_refresh_returns_the_refresh_error() {
        let fake = FakeHttpTransport::new(|request| {
            let message = if path(request) == REFRESH_PATH {
                "Refresh token invalid or expired."
            } else {
                "Auth token invalid"
            };
            json_response(401, json!({"code": 16, "message": message}))
        });
        let session = session_expiring_in(3600, 7200);

        let result = client(&fake).get_account(&session).await;

        assert!(
            matches!(&result, Err(Error::Api { status: 401, message, .. })
                if message == "Refresh token invalid or expired."),
            "got {result:?}"
        );
        assert_eq!(paths(&fake), [ACCOUNT_PATH, REFRESH_PATH]);
    }

    #[tokio::test]
    async fn expiring_without_refresh_token_and_persistent_401_is_returned() {
        let fake = fake(|_| 401);
        let session = session_without_refresh_token(5);

        let result = client(&fake).get_account(&session).await;

        assert!(
            matches!(result, Err(Error::Api { status: 401, .. })),
            "got {result:?}"
        );
        assert_eq!(paths(&fake), [ACCOUNT_PATH]);
    }

    /// Answers like Nakama: a refresh with `vars` replaces the session's vars
    /// and one without keeps them (the initial session has none). Refreshes
    /// without vars, the automatic ones, answer slowly, so an automatic
    /// refresh that is not serialised with a manual one lands last.
    struct VarsServer;

    impl HttpTransport for VarsServer {
        fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>> {
            Box::pin(async move {
                if path(&request) != REFRESH_PATH {
                    return Ok(json_response(200, json!({"user": {"id": "user-1"}})));
                }
                let body = json_body(&request);
                let vars: Vec<(String, String)> = body["vars"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_owned()))
                    .collect();
                let delay = if vars.is_empty() { 200 } else { 10 };
                futures_timer::Delay::new(Duration::from_millis(delay)).await;
                let vars: Vec<(&str, &str)> =
                    vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
                let expires = now_unix() + 3600;
                Ok(json_response(
                    200,
                    json!({
                        "token": fake_jwt("user-1", "bob", expires, &vars),
                        "refresh_token": fake_jwt("user-1", "bob", expires + 3600, &vars),
                    }),
                ))
            })
        }
    }

    /// A manual refresh is serialised with an automatic one on the same
    /// session, so the caller's vars are never overwritten by a refresh
    /// that started earlier.
    #[tokio::test]
    async fn manual_refresh_vars_survive_a_concurrent_auto_refresh() {
        let client = Client::with_transport(ClientConfig::default(), Arc::new(VarsServer));
        let session = session_expiring_in(5, 7200);
        let vars = HashMap::from([("level".to_owned(), "2".to_owned())]);

        let (account, manual) = futures::join!(
            client.get_account(&session),
            client.session_refresh(&session, vars),
        );
        account.unwrap();
        manual.unwrap();

        assert_eq!(session.vars().get("level").map(String::as_str), Some("2"));
    }
}
