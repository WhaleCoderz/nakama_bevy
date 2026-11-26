//! Authentication endpoints and their shared options.

use super::request::call;
use super::{Client, Inner};
use crate::routes::{self, Route};
use crate::{Error, Session, api};
use serde::Serialize;
use std::collections::HashMap;
use std::future::Future;

/// Options shared by the `authenticate_*` calls.
#[derive(Debug, Clone)]
pub struct AuthOptions {
    /// Create the account if it does not exist yet.
    pub create: bool,
    /// Username for a newly created account; `None` lets the server pick one.
    pub username: Option<String>,
    /// Custom variables bundled into the session token.
    pub vars: HashMap<String, String>,
}

impl Default for AuthOptions {
    fn default() -> Self {
        AuthOptions {
            create: true,
            username: None,
            vars: HashMap::new(),
        }
    }
}

impl AuthOptions {
    /// Splits the options into query parameters and the body's `vars`.
    pub(super) fn into_parts(self) -> (Vec<(&'static str, String)>, HashMap<String, String>) {
        let mut query = vec![("create", self.create.to_string())];
        if let Some(username) = self.username {
            query.push(("username", username));
        }
        (query, self.vars)
    }
}

impl Client {
    /// Authenticates with a device id (10–128 characters).
    pub fn authenticate_device(
        &self,
        id: &str,
        opts: AuthOptions,
    ) -> impl Future<Output = Result<Session, Error>> + Send + use<> {
        let (query, vars) = opts.into_parts();
        let body = api::AccountDevice {
            id: id.to_owned(),
            vars,
        };
        self.run(move |inner| async move {
            authenticate(&inner, &routes::AUTHENTICATE_DEVICE, &query, &body).await
        })
    }

    /// Authenticates with an email address and password (at least 8 characters).
    pub fn authenticate_email(
        &self,
        email: &str,
        password: &str,
        opts: AuthOptions,
    ) -> impl Future<Output = Result<Session, Error>> + Send + use<> {
        let (query, vars) = opts.into_parts();
        let body = api::AccountEmail {
            email: email.to_owned(),
            password: password.to_owned(),
            vars,
        };
        self.run(move |inner| async move {
            authenticate(&inner, &routes::AUTHENTICATE_EMAIL, &query, &body).await
        })
    }

    /// Authenticates with a custom id (6–128 characters), e.g. from your own
    /// identity service.
    pub fn authenticate_custom(
        &self,
        id: &str,
        opts: AuthOptions,
    ) -> impl Future<Output = Result<Session, Error>> + Send + use<> {
        let (query, vars) = opts.into_parts();
        let body = api::AccountCustom {
            id: id.to_owned(),
            vars,
        };
        self.run(move |inner| async move {
            authenticate(&inner, &routes::AUTHENTICATE_CUSTOM, &query, &body).await
        })
    }
}

/// Sends an authenticate request and parses the returned session.
pub(super) async fn authenticate<B: Serialize>(
    inner: &Inner,
    route: &Route,
    query: &[(&str, String)],
    account: &B,
) -> Result<Session, Error> {
    let session: api::Session = call(inner, route, query, Some(account), None).await?;
    Session::from_api(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::{client, header, json_body, session_response};
    use crate::testing::FakeHttpTransport;
    use crate::transport::{HttpMethod, HttpRequest};
    use url::Url;

    fn path(request: &HttpRequest) -> String {
        Url::parse(&request.url).unwrap().path().to_owned()
    }

    fn query(request: &HttpRequest) -> Vec<(String, String)> {
        let url = Url::parse(&request.url).unwrap();
        url.query_pairs().into_owned().collect()
    }

    fn pair(key: &str, value: &str) -> (String, String) {
        (key.to_owned(), value.to_owned())
    }

    #[tokio::test]
    async fn authenticate_device_builds_request() {
        let fake = FakeHttpTransport::new(|_| session_response("user-1"));
        let opts = AuthOptions {
            username: Some("bob".into()),
            ..AuthOptions::default()
        };

        let session = client(&fake)
            .authenticate_device("device-0001", opts)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(path(request), "/v2/account/authenticate/device");
        assert_eq!(
            query(request),
            [pair("create", "true"), pair("username", "bob")]
        );
        assert_eq!(
            header(request, "Authorization"),
            Some("Basic ZGVmYXVsdGtleTo=")
        );
        assert_eq!(header(request, "Content-Type"), Some("application/json"));
        assert_eq!(json_body(request), serde_json::json!({"id": "device-0001"}));
        assert_eq!(session.user_id(), "user-1");
        assert!(session.created());
    }

    #[tokio::test]
    async fn username_is_percent_encoded() {
        let fake = FakeHttpTransport::new(|_| session_response("user-1"));
        let username = "joão silva&x=1";
        let opts = AuthOptions {
            username: Some(username.into()),
            ..AuthOptions::default()
        };

        client(&fake)
            .authenticate_device("device-0001", opts)
            .await
            .unwrap();

        let pairs = query(&fake.requests()[0]);
        assert_eq!(pairs, [pair("create", "true"), pair("username", username)]);
        assert!(!pairs.iter().any(|(key, _)| key == "x"), "{pairs:?}");
    }

    #[tokio::test]
    async fn email_and_custom_send_vars_and_create_false() {
        let fake = FakeHttpTransport::new(|_| session_response("user-1"));
        let client = client(&fake);
        let opts = AuthOptions {
            create: false,
            username: None,
            vars: HashMap::from([("k".to_owned(), "v".to_owned())]),
        };

        client
            .authenticate_email("a@example.com", "password-1234", opts.clone())
            .await
            .unwrap();
        client.authenticate_custom("custom-1", opts).await.unwrap();

        let requests = fake.requests();
        let [email, custom] = &requests[..] else {
            panic!("expected two requests, got {requests:?}");
        };
        assert_eq!(path(email), "/v2/account/authenticate/email");
        assert_eq!(query(email), [pair("create", "false")]);
        assert_eq!(
            json_body(email),
            serde_json::json!({
                "email": "a@example.com", "password": "password-1234", "vars": {"k": "v"},
            })
        );
        assert_eq!(path(custom), "/v2/account/authenticate/custom");
        assert_eq!(query(custom), [pair("create", "false")]);
        assert_eq!(
            json_body(custom),
            serde_json::json!({"id": "custom-1", "vars": {"k": "v"}})
        );
    }
}
