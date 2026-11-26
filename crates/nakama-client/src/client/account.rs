//! Healthcheck, session refresh/logout and account endpoints.

use super::Client;
use super::refresh::{bearer_call, bearer_call_unit, refresh};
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
    pub fn session_refresh(
        &self,
        session: &Session,
        vars: HashMap<String, String>,
    ) -> impl Future<Output = Result<Session, Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            refresh(&inner, &session, vars).await?;
            Ok(session)
        })
    }

    /// Logs the session out, invalidating its auth and refresh tokens.
    pub fn session_logout(
        &self,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            let data = session.data();
            let body = api::SessionLogoutRequest {
                token: data.token.clone(),
                refresh_token: data.refresh_token.clone(),
            };
            call_unit(
                &inner,
                &routes::SESSION_LOGOUT,
                &[],
                Some(&body),
                Some(&data.token),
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
    /// by one. Build `update` with `Some(value.to_owned().into())`:
    ///
    /// ```
    /// # use nakama_client::api;
    /// let update = api::UpdateAccountRequest {
    ///     display_name: Some("Ada".to_owned().into()),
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
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use serde_json::json;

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

    #[tokio::test]
    async fn session_logout_sends_both_tokens() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        client(&fake).session_logout(&session).await.unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(request.url, "http://127.0.0.1:7350/v2/session/logout");
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(
            json_body(request),
            json!({"token": session.token(), "refresh_token": session.refresh_token()})
        );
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
            .get_users(&session, &["a", "b"], &["c"], &[])
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = [("ids", "a"), ("ids", "b"), ("usernames", "c")]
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
            display_name: Some("Bob".to_owned().into()),
            location: Some("Porto".to_owned().into()),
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
