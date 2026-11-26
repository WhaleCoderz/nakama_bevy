//! Session refresh: the shared refresh call and the bearer-call wrapper that
//! refreshes automatically (single-flight, with one retry after a 401).

use super::Inner;
use super::request::{call, call_unit};
use crate::routes::Route;
use crate::session::now_unix;
use crate::{Error, Session, SessionData, api, routes};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::future::Future;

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
    with_bearer(inner, session, |token| async move {
        call(inner, route, query, body, Some(&token)).await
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
    with_bearer(inner, session, |token| async move {
        call_unit(inner, route, query, body, Some(&token)).await
    })
    .await
}

/// Runs `send` with the session token: refresh first when expiring, retry
/// once after a 401. With `auto_refresh` off, `send` runs once.
async fn with_bearer<T, F, Fut>(inner: &Inner, session: &Session, send: F) -> Result<T, Error>
where
    F: Fn(String) -> Fut,
    Fut: Future<Output = Result<T, Error>>,
{
    if !inner.config.auto_refresh {
        return send(session.token()).await;
    }
    let refreshed = ensure_fresh(inner, session).await?;
    let sent = session.token();
    match send(sent.clone()).await {
        Err(Error::Api { status: 401, .. }) if !refreshed && has_refresh_token(session) => {
            refresh_if_token_unchanged(inner, session, &sent).await?;
            send(session.token()).await
        }
        result => result,
    }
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
    use crate::client::fixtures::{header, json_body};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpRequest;
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    const REFRESH_PATH: &str = "/v2/account/session/refresh";
    const ACCOUNT_PATH: &str = "/v2/account";
    const FRESH_LIFETIME: i64 = 3600;

    fn now() -> i64 {
        now_unix()
    }

    /// A session whose token expires in `exp_in` seconds and refresh token in
    /// `refresh_exp_in` seconds (both relative to the real clock).
    fn session_expiring_in(exp_in: i64, refresh_exp_in: i64) -> Session {
        let token = fake_jwt("user-1", "bob", now() + exp_in, &[]);
        let refresh = fake_jwt("user-1", "bob", now() + refresh_exp_in, &[]);
        Session::restore(&token, &refresh).unwrap()
    }

    fn path(request: &HttpRequest) -> &str {
        request.url.strip_prefix("http://127.0.0.1:7350").unwrap()
    }

    fn paths(fake: &FakeHttpTransport) -> Vec<String> {
        fake.requests().iter().map(|r| path(r).to_owned()).collect()
    }

    /// A refresh response whose tokens differ on every call, as the fake
    /// clock does not move between refreshes.
    fn refresh_response() -> serde_json::Value {
        static NONCE: AtomicUsize = AtomicUsize::new(0);
        let nonce = NONCE.fetch_add(1, Ordering::SeqCst).to_string();
        let vars = [("nonce", nonce.as_str())];
        json!({
            "created": true,
            "token": fake_jwt("user-1", "bob", now() + FRESH_LIFETIME, &vars),
            "refresh_token": fake_jwt("user-1", "bob", now() + 2 * FRESH_LIFETIME, &vars),
        })
    }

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

        client(&fake).get_account(&session).await.unwrap();

        assert_eq!(paths(&fake), [REFRESH_PATH, ACCOUNT_PATH]);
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

        let calls = futures::join!(
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
            client.get_account(&session),
        );
        calls.0.unwrap();
        calls.4.unwrap();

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
        let token = fake_jwt("user-1", "bob", now() + exp_in, &[]);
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
}
