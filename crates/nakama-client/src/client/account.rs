//! Healthcheck, session refresh/logout and account endpoints.

use super::request::{NO_BODY, call, call_unit};
use super::{Client, Inner};
use crate::{Error, Session, SessionData, api, routes};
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
            let token = session.token();
            call(&inner, &routes::GET_ACCOUNT, &[], NO_BODY, Some(&token)).await
        })
    }
}

/// Refreshes `session` in place and broadcasts it on `session_refreshed`.
async fn refresh(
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
    session.replace(SessionData::clone(&fresh.data()));
    // An error only means nobody is subscribed, which is fine.
    let _ = inner.session_refreshed.send(session.clone());
    Ok(())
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
}
