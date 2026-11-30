//! Healthcheck, session refresh/logout and account endpoints.

use super::Client;
use super::refresh::{bearer_call, bearer_call_unit, refresh, with_bearer};
use super::request::{NO_BODY, call_unit};
use crate::{Error, Session, api, routes};
use std::collections::HashMap;
use std::future::Future;

impl Client {
    /// Checks that the server is up.
    pub fn healthcheck(&self) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.run(|inner| async move {
            call_unit(&inner, &routes::HEALTHCHECK, &[], NO_BODY, None).await
        })
    }

    /// Exchanges the session's refresh token for new tokens. Non-empty `vars`
    /// replace the session variables; an empty map keeps the current ones.
    ///
    /// Updates `session` in place (every clone sees the new tokens), returns
    /// the same handle and announces it on [`Client::session_refreshed`].
    /// It waits for an automatic refresh of the same session that is in
    /// flight, so that refresh cannot overwrite the new tokens and `vars`.
    pub fn session_refresh(
        &self,
        session: &Session,
        vars: HashMap<String, String>,
    ) -> impl Future<Output = Result<Session, Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            let refreshing = session.refresh_lock().lock().await;
            refresh(&inner, &session, vars).await?;
            drop(refreshing);
            Ok(session)
        })
    }

    /// Logs the session out, invalidating its auth and refresh tokens.
    ///
    /// Like every authenticated call, it first refreshes a token that is
    /// about to expire, and refreshes and resends once after a 401. Nakama
    /// rejects an expired token before it logs anything out, so this lets a
    /// game log out after idling past the token's lifetime. The body carries
    /// the tokens in use after any refresh.
    ///
    /// If the session is about to expire, it is refreshed first, so `session_refreshed` receivers get the new tokens right before they are revoked; do not persist tokens from that broadcast after calling this method.
    ///
    /// [`Error::SessionExpired`] means the refresh token has expired too, so
    /// the session cannot be renewed: treat it as already logged out.
    ///
    /// nakama-cpp: `sessionLogout`.
    pub fn session_logout(
        &self,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            let inner = &*inner;
            with_bearer(
                inner,
                &session,
                |_| true,
                |data| async move {
                    let body = api::SessionLogoutRequest {
                        token: data.token.clone(),
                        refresh_token: data.refresh_token.clone(),
                    };
                    let route = &routes::SESSION_LOGOUT;
                    call_unit(inner, route, &[], Some(&body), Some(&data.token)).await
                },
            )
            .await
        })
    }

    /// Fetches the account of the session's user.
    pub fn get_account(
        &self,
        session: &Session,
    ) -> impl Future<Output = Result<api::Account, Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            bearer_call(&inner, &routes::GET_ACCOUNT, &[], NO_BODY, &session).await
        })
    }

    /// Updates the account of the session's user. Only the fields set in
    /// `update` change; `None` fields are left as they are.
    ///
    /// Equivalent to nakama-cpp `updateAccount`, which takes the fields one
    /// by one. Build `update` with `Some(value.into())`:
    ///
    /// ```
    /// # use nakama_client::api;
    /// let update = api::UpdateAccountRequest {
    ///     display_name: Some("Ada".into()),
    ///     ..Default::default()
    /// };
    /// ```
    pub fn update_account(
        &self,
        session: &Session,
        update: api::UpdateAccountRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            bearer_call_unit(
                &inner,
                &routes::UPDATE_ACCOUNT,
                &[],
                Some(&update),
                &session,
            )
            .await
        })
    }

    /// Deletes the account of the session's user. This cannot be undone.
    ///
    /// Equivalent to nakama-cpp `deleteAccount`.
    pub fn delete_account(
        &self,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            bearer_call_unit(&inner, &routes::DELETE_ACCOUNT, &[], NO_BODY, &session).await
        })
    }

    /// Fetches users by user id, username and Facebook id. Empty slices send
    /// no query key; unknown users are left out of the result.
    ///
    /// Equivalent to nakama-cpp `getUsers`.
    pub fn get_users(
        &self,
        session: &Session,
        ids: &[&str],
        usernames: &[&str],
        facebook_ids: &[&str],
    ) -> impl Future<Output = Result<api::Users, Error>> + Send + use<> {
        let session = session.clone();
        let query: Vec<(&str, String)> = [
            ("ids", ids),
            ("usernames", usernames),
            ("facebook_ids", facebook_ids),
        ]
        .into_iter()
        .flat_map(|(key, values)| values.iter().map(move |value| (key, (*value).to_owned())))
        .collect();
        self.run(move |inner| async move {
            bearer_call(&inner, &routes::GET_USERS, &query, NO_BODY, &session).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::{
        FAR_FUTURE, REFRESH_PATH, client, header, json_body, path, paths, refresh_response,
        session_expiring_in,
    };
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::{HttpMethod, HttpRequest};
    use serde_json::json;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const LOGOUT_PATH: &str = "/v2/session/logout";

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    #[tokio::test]
    async fn healthcheck_sends_no_auth_header() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        client(&fake).healthcheck().await.unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(request.url, "http://127.0.0.1:7350/healthcheck");
        assert_eq!(header(request, "Authorization"), None);
        assert_eq!(request.body, None);
    }

    #[tokio::test]
    async fn bearer_header_on_get_account() {
        let fake =
            FakeHttpTransport::new(|_| json_response(200, json!({"user": {"id": "user-1"}})));
        let session = session();

        let account = client(&fake).get_account(&session).await.unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(request.url, "http://127.0.0.1:7350/v2/account");
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(account.user.unwrap().id, "user-1");
    }

    #[tokio::test]
    async fn session_refresh_updates_handle_and_broadcasts() {
        let new_token = fake_jwt("user-1", "bob", FAR_FUTURE + 10, &[]);
        let new_refresh = fake_jwt("user-1", "bob", FAR_FUTURE + 20, &[]);
        let response = json_response(
            200,
            json!({"token": new_token, "refresh_token": new_refresh}),
        );
        let fake = FakeHttpTransport::new(move |_| response.clone());
        let client = client(&fake);
        let session = session();
        let old_refresh = session.refresh_token();
        let mut refreshed = client.session_refreshed();

        let returned = client
            .session_refresh(&session, HashMap::new())
            .await
            .unwrap();

        assert_eq!(session.token(), new_token);
        assert_eq!(session.refresh_token(), new_refresh);
        assert_eq!(returned.token(), new_token);
        assert_eq!(refreshed.try_recv().unwrap().token(), new_token);
        let request = &fake.requests()[0];
        assert_eq!(
            header(request, "Authorization"),
            Some("Basic ZGVmYXVsdGtleTo=")
        );
        assert_eq!(json_body(request), json!({"token": old_refresh}));
    }

    /// Answers refreshes with a fresh session and the n-th logout with
    /// status `logout(n)`.
    fn logout_fake(
        logout: impl Fn(usize) -> u16 + Send + Sync + 'static,
    ) -> Arc<FakeHttpTransport> {
        let logouts = AtomicUsize::new(0);
        FakeHttpTransport::new(move |request| {
            if path(request) == REFRESH_PATH {
                return json_response(200, refresh_response());
            }
            match logout(logouts.fetch_add(1, Ordering::SeqCst) + 1) {
                200 => json_response(200, json!({})),
                status => json_response(status, json!({"code": 16, "message": "no"})),
            }
        })
    }

    /// Asserts a logout that carries the current tokens of `session` in
    /// both the `Authorization` header and the body.
    fn assert_logout(request: &HttpRequest, session: &Session) {
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(request.url, "http://127.0.0.1:7350/v2/session/logout");
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(
            json_body(request),
            json!({"token": session.token(), "refresh_token": session.refresh_token()})
        );
    }

    #[tokio::test]
    async fn session_logout_sends_both_tokens() {
        let fake = logout_fake(|_| 200);
        let session = session();

        client(&fake).session_logout(&session).await.unwrap();

        assert_eq!(paths(&fake), [LOGOUT_PATH]);
        assert_logout(&fake.requests()[0], &session);
    }

    /// Nakama rejects an expired bearer before its logout handler runs, so
    /// an expiring token is refreshed first and the new tokens logged out.
    #[tokio::test]
    async fn session_logout_refreshes_an_expiring_token_first() {
        let fake = logout_fake(|_| 200);
        let session = session_expiring_in(5, 7200);
        let old = session.token();

        client(&fake).session_logout(&session).await.unwrap();

        assert_eq!(paths(&fake), [REFRESH_PATH, LOGOUT_PATH]);
        assert_ne!(session.token(), old);
        assert_logout(&fake.requests()[1], &session);
    }

    #[tokio::test]
    async fn session_logout_resends_the_new_tokens_after_401() {
        let fake = logout_fake(|n| if n == 1 { 401 } else { 200 });
        let session = session();
        let old = session.token();

        client(&fake).session_logout(&session).await.unwrap();

        assert_eq!(paths(&fake), [LOGOUT_PATH, REFRESH_PATH, LOGOUT_PATH]);
        assert_ne!(session.token(), old);
        assert_logout(&fake.requests()[2], &session);
    }

    #[tokio::test]
    async fn session_logout_with_expired_refresh_token_is_session_expired() {
        let fake = logout_fake(|_| 200);
        let session = session_expiring_in(5, -1);

        let result = client(&fake).session_logout(&session).await;

        assert_eq!(result, Err(Error::SessionExpired));
        assert!(fake.requests().is_empty());
    }

    fn query_pairs(request: &crate::transport::HttpRequest) -> Vec<(String, String)> {
        url::Url::parse(&request.url)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect()
    }

    #[tokio::test]
    async fn get_users_repeats_query_keys() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({"users": []})));
        let session = session();

        client(&fake)
            .get_users(&session, &["a", "b"], &["c"], &["fb-1", "fb-2"])
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = [
            ("ids", "a"),
            ("ids", "b"),
            ("usernames", "c"),
            ("facebook_ids", "fb-1"),
            ("facebook_ids", "fb-2"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(
            request.url.split('?').next(),
            Some("http://127.0.0.1:7350/v2/user")
        );
        assert_eq!(query_pairs(request), expected);
        let auth = format!("Bearer {}", session.token());
        assert_eq!(header(request, "Authorization"), Some(auth.as_str()));
    }

    #[tokio::test]
    async fn get_users_sends_no_query_for_empty_slices() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .get_users(&session(), &[], &[], &[])
            .await
            .unwrap();

        assert_eq!(fake.requests()[0].url, "http://127.0.0.1:7350/v2/user");
    }

    #[tokio::test]
    async fn update_account_sends_put_body() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();
        let update = api::UpdateAccountRequest {
            display_name: Some("Bob".into()),
            location: Some("Porto".into()),
            ..Default::default()
        };

        client(&fake)
            .update_account(&session, update)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let auth = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Put);
        assert_eq!(request.url, "http://127.0.0.1:7350/v2/account");
        assert_eq!(header(request, "Authorization"), Some(auth.as_str()));
        assert_eq!(
            json_body(request),
            json!({"display_name": "Bob", "location": "Porto"})
        );
    }

    #[tokio::test]
    async fn delete_account_sends_bearer_delete() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        client(&fake).delete_account(&session).await.unwrap();

        let request = &fake.requests()[0];
        let auth = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Delete);
        assert_eq!(request.url, "http://127.0.0.1:7350/v2/account");
        assert_eq!(header(request, "Authorization"), Some(auth.as_str()));
        assert_eq!(request.body, None);
    }
}
