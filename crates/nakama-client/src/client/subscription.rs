//! Subscription validation, lookup and listing (REST).

use super::Client;
use super::purchase::ValidatePurchaseBody;
use super::refresh::{bearer_call, bearer_call_at, rpc_call_at};
use super::request::{NO_BODY, expand_path, path_segment};
use crate::{Error, Session, api, routes};
use serde::Serialize;
use std::future::Future;

/// The body of `POST /v2/iap/subscription`. Absent keys are not sent.
#[derive(Serialize)]
struct ListSubscriptionsBody {
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<String>,
}

impl Client {
    /// Validates a subscription with a provider registered on the server.
    ///
    /// Nakama answers with `provider` set to the provider's name. On the
    /// wire, `store` carries the provider's code (100 for the test server's
    /// `fakestore`; Nakama 3.42 sends enums as numbers; from the 3.42 source,
    /// `server/core_subscription.go:630`:
    /// `store: api.StoreProvider(provider.storeCode)`). The client decodes
    /// that unknown value to 0, which reads as `AppleAppStore`, so read
    /// `provider`, not `store`, for a runtime provider. `provider` is empty
    /// for the built-in stores; a non-empty `provider` means `store` cannot
    /// be trusted.
    ///
    /// `persist` is `None` to send no `persist` key (the server then stores
    /// the subscription, as the live tests pin) or `Some(false)` to validate
    /// without storing the subscription. `provider` must not contain `/` and
    /// must not be `.` or `..`: the call fails with [`Error::InvalidArgument`]
    /// and sends no request.
    ///
    /// `payload` is a `google.protobuf.Struct`, so its numbers travel as
    /// doubles: send 64-bit ids as strings.
    ///
    /// A runtime provider that answers with code 16 (`Unauthenticated`)
    /// becomes a 401, which the client returns as it is: only Nakama's own
    /// `Auth token invalid` 401 refreshes the session and resends the
    /// payload once (`client/refresh.rs`), so a provider's rejection is
    /// never validated twice.
    ///
    /// For a stored subscription, `provider_response` comes back as a JSON
    /// string that holds the store's JSON, encoded twice (from the 3.42
    /// source, `server/core_subscription.go:888`, `:896-897`). With `persist`
    /// `Some(false)` it is the store's JSON as is.
    ///
    /// Pinned against Nakama 3.42 with the test server's `fakestore` provider
    /// (`tests/subscriptions.rs`):
    /// - A valid payload returns the subscription with the sent
    ///   `original_transaction_id` and `product_id`, the session user and
    ///   `provider` `"fakestore"`. It is `active` while its expiry is in the
    ///   future and inactive once it has passed, and it is stored either way.
    /// - With `Some(false)` nothing is stored: [`Client::get_subscription`]
    ///   answers 404 `NotFound` `subscription not found` and
    ///   [`Client::list_subscriptions`] lacks it.
    /// - An unknown provider: 400 `InvalidArgument`
    ///   `IAP provider not found: nostore`.
    /// - An empty `provider` reaches the generic handler: 400
    ///   `InvalidArgument` `Provider cannot be empty.`
    /// - A `provider` named like a built-in store shares its URL with the
    ///   store-specific route, and the store's handler answers, not the
    ///   generic one. `apple` with a generic payload gets 400
    ///   `InvalidArgument` `Receipt cannot be empty.` Use
    ///   [`Client::validate_subscription_apple`] and
    ///   [`Client::validate_subscription_google`] for the built-in stores.
    /// - A payload the provider rejects fails with the provider's own error:
    ///   a `fakestore` payload without `original_transaction_id` gets 400
    ///   `InvalidArgument` `fakestore: original_transaction_id is required`.
    ///   The provider's own gRPC code and message pass through (from the 3.42
    ///   source, `server/core_subscription.go:604-606`).
    ///
    /// From the 3.42 source (`server/core_subscription.go`), a provider that
    /// returns no subscription gets `Invalid Receipt. No subscriptions found.`
    /// (`:611`), and one that returns an empty original transaction id gets
    /// `Invalid Receipt. Original transaction ID is required.` (`:620`).
    ///
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidateSubscriptionAsync`.
    pub fn validate_subscription(
        &self,
        session: &Session,
        provider: &str,
        payload: pbjson_types::Struct,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidateIapSubscriptionResponse, Error>> + Send + use<>
    {
        let session = session.clone();
        let path = path_segment("provider", provider).and_then(|provider| {
            expand_path(
                routes::VALIDATE_SUBSCRIPTION.path,
                &[("provider", provider)],
            )
        });
        let body = ValidatePurchaseBody { payload, persist };
        self.run(move |inner| async move {
            let route = &routes::VALIDATE_SUBSCRIPTION;
            rpc_call_at(&inner, route, &path?, Some(&body), &session).await
        })
    }

    /// Validates an Apple App Store subscription receipt.
    ///
    /// `receipt` is the base64 receipt data or a StoreKit 2 JWS. `persist` is
    /// `None` to send no `persist` key (the server default is `true`) or
    /// `Some(false)` to validate without storing. The validated subscription
    /// is in `validated_subscription`. For a stored subscription,
    /// `provider_response` is a JSON string that holds the store's JSON,
    /// encoded twice (from the 3.42 source, `server/core_subscription.go:888`,
    /// `:896-897`); with `Some(false)` it is the store's JSON as is.
    ///
    /// Pinned against Nakama 3.42 (`tests/subscriptions.rs`), which has no
    /// Apple credentials:
    /// - An empty `receipt` fails with 400 `InvalidArgument`
    ///   `Receipt cannot be empty.` The check is in
    ///   `server/api_subscription.go` and runs before any configuration check.
    /// - A receipt with no `.` fails with 400 `FailedPrecondition`
    ///   `Apple IAP is not configured.`
    ///
    /// From the 3.42 source (`server/core_subscription.go`), a receipt that
    /// does not split into three parts on `.` takes the legacy path, which
    /// checks the configuration before it calls Apple; with a shared secret
    /// configured, it calls Apple's `verifyReceipt`. A receipt with exactly
    /// two dots takes the JWS path instead.
    ///
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidateSubscriptionAppleAsync`.
    pub fn validate_subscription_apple(
        &self,
        session: &Session,
        receipt: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidateSubscriptionResponse, Error>> + Send + use<> {
        let fields = vec![("receipt", receipt.to_owned())];
        self.validate_store(
            session,
            &routes::VALIDATE_SUBSCRIPTION_APPLE,
            fields,
            persist,
        )
    }

    /// Validates a Google Play subscription receipt.
    ///
    /// `receipt` is the JSON-encoded Google receipt. `persist` is `None` to
    /// send no `persist` key (the server default is `true`) or `Some(false)`
    /// to validate without storing. The validated subscription is in
    /// `validated_subscription`. For a stored subscription,
    /// `provider_response` is a JSON string that holds the store's JSON,
    /// encoded twice (from the 3.42 source, `server/core_subscription.go:888`,
    /// `:896-897`); with `Some(false)` it is the store's JSON as is.
    ///
    /// Pinned against Nakama 3.42 (`tests/subscriptions.rs`), which has no
    /// Google credentials: the configuration is checked before the receipt,
    /// so any `receipt`, even an empty one, fails with 400
    /// `FailedPrecondition` `Google IAP is not configured.` From the 3.42
    /// source (`server/api_subscription.go`), a configured server then
    /// rejects an empty `receipt` with `Receipt cannot be empty.`
    ///
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidateSubscriptionGoogleAsync`.
    pub fn validate_subscription_google(
        &self,
        session: &Session,
        receipt: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidateSubscriptionResponse, Error>> + Send + use<> {
        let fields = vec![("receipt", receipt.to_owned())];
        self.validate_store(
            session,
            &routes::VALIDATE_SUBSCRIPTION_GOOGLE,
            fields,
            persist,
        )
    }

    /// Fetches one stored subscription of the session's user by `product_id`.
    ///
    /// `product_id` must not contain `/` and must not be `.` or `..`: the
    /// call fails with [`Error::InvalidArgument`] and sends no request. Any
    /// other character is percent-encoded.
    ///
    /// On the wire, `store` carries the provider's code for a runtime provider
    /// (100 for `fakestore`; from the 3.42 source,
    /// `server/core_subscription.go:630`). The client decodes that unknown
    /// value to 0, which reads as `AppleAppStore`, so read `provider`, not
    /// `store`, for a runtime provider. `provider` is empty for the built-in
    /// stores; a non-empty `provider` means `store` cannot be trusted.
    ///
    /// `provider_response` is a JSON string that holds the store's JSON,
    /// encoded twice (from the 3.42 source, `server/core_subscription.go:888`,
    /// `:896-897`).
    ///
    /// Pinned against Nakama 3.42 (`tests/subscriptions.rs`): a product the
    /// user has no stored subscription for, one validated with `persist`
    /// `Some(false)`, and an empty `product_id` all fail with 404 `NotFound`
    /// `subscription not found`. After validating with `fakestore`, the
    /// stored subscription has the same ids and `active` as the validation
    /// answered.
    ///
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `GetSubscriptionAsync`.
    pub fn get_subscription(
        &self,
        session: &Session,
        product_id: &str,
    ) -> impl Future<Output = Result<api::ValidatedSubscription, Error>> + Send + use<> {
        let session = session.clone();
        let path = path_segment("product_id", product_id).and_then(|product_id| {
            expand_path(routes::GET_SUBSCRIPTION.path, &[("productId", product_id)])
        });
        self.run(move |inner| async move {
            let route = &routes::GET_SUBSCRIPTION;
            bearer_call_at(&inner, route, &path?, &[], NO_BODY, &session).await
        })
    }

    /// Lists the session user's stored subscriptions, page by page.
    ///
    /// `limit` is `None` to send no `limit` key, which gives a page of 100
    /// (from the 3.42 source, `server/api_subscription.go:222`). `cursor` is
    /// `None` for the first page, or the `cursor` of the previous
    /// [`api::SubscriptionList`] for the next one. `prev_cursor` is the
    /// cursor to send to retrieve the previous page, if any (the proto's
    /// words). A malformed cursor fails with 500 `Unknown`
    /// `subscriptions list cursor invalid`, not a 400.
    ///
    /// On the wire, `store` carries the provider's code for a runtime provider
    /// (100 for `fakestore`; from the 3.42 source,
    /// `server/core_subscription.go:630`). The client decodes that unknown
    /// value to 0, which reads as `AppleAppStore`, so read `provider`, not
    /// `store`, for a runtime provider. `provider` is empty for the built-in
    /// stores; a non-empty `provider` means `store` cannot be trusted. A page
    /// can mix both kinds of row. Each row's `provider_response` is a JSON
    /// string that holds the store's JSON, encoded twice (from the 3.42
    /// source, `server/core_subscription.go:888`, `:896-897`).
    ///
    /// Pinned against Nakama 3.42 (`tests/subscriptions.rs`):
    /// - Expired subscriptions are listed, with `active` false.
    /// - With `limit` `Some(2)` and three subscriptions, the first page has 2
    ///   rows and a `cursor`; the cursor returns the third.
    /// - A `limit` of 0 or 101 fails with 400 `InvalidArgument`
    ///   `Invalid limit - limit must be between 1 and 1000.` The text says
    ///   1000 but the check enforces 100: 1 and 100 are accepted.
    ///
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ListSubscriptionsAsync`.
    pub fn list_subscriptions(
        &self,
        session: &Session,
        limit: Option<i32>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::SubscriptionList, Error>> + Send + use<> {
        let session = session.clone();
        let body = ListSubscriptionsBody {
            limit,
            cursor: cursor.map(str::to_owned),
        };
        self.run(move |inner| async move {
            bearer_call(
                &inner,
                &routes::LIST_SUBSCRIPTIONS,
                &[],
                Some(&body),
                &session,
            )
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::Session;
    use crate::client::fixtures::{
        FAR_FUTURE, REFRESH_PATH, client, header, json_body, path, paths, refresh_response,
    };
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use serde_json::json;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    fn payload() -> pbjson_types::Struct {
        serde_json::from_value(json!({"original_transaction_id": "o1"})).unwrap()
    }

    fn assert_call(
        fake: &FakeHttpTransport,
        session: &Session,
        method: HttpMethod,
        path: &str,
    ) -> crate::transport::HttpRequest {
        let request = fake.requests().remove(0);
        assert_eq!(request.method, method);
        assert!(request.url.ends_with(path), "{}", request.url);
        assert_eq!(
            header(&request, "Authorization"),
            Some(format!("Bearer {}", session.token()).as_str())
        );
        request
    }

    #[tokio::test]
    async fn validate_subscription_posts_to_the_provider_path() {
        let reply =
            json!({"subscription": {"product_id": "p", "active": true, "provider": "fakestore"}});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();

        let response = client(&fake)
            .validate_subscription(&session, "fakestore", payload(), Some(false))
            .await
            .unwrap();

        let request = assert_call(
            &fake,
            &session,
            HttpMethod::Post,
            "/v2/iap/subscription/fakestore",
        );
        assert_eq!(
            json_body(&request),
            json!({"payload": {"original_transaction_id": "o1"}, "persist": false})
        );
        let subscription = response.subscription.unwrap();
        assert!(subscription.active);
        assert_eq!(subscription.provider, "fakestore");
    }

    #[tokio::test]
    async fn validate_subscription_omits_persist_by_default() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let call = client(&fake).validate_subscription(&session(), "fakestore", payload(), None);
        call.await.unwrap();

        let body = json_body(&fake.requests()[0]);
        assert_eq!(body, json!({"payload": {"original_transaction_id": "o1"}}));
    }

    #[tokio::test]
    async fn validate_subscription_apple_posts_the_receipt() {
        let reply =
            json!({"validated_subscription": {"product_id": "p", "store": "APPLE_APP_STORE"}});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();

        let response = client(&fake)
            .validate_subscription_apple(&session, "r1", None)
            .await
            .unwrap();

        let request = assert_call(
            &fake,
            &session,
            HttpMethod::Post,
            "/v2/iap/subscription/apple",
        );
        assert_eq!(json_body(&request), json!({"receipt": "r1"}));
        assert_eq!(response.validated_subscription.unwrap().product_id, "p");
    }

    #[tokio::test]
    async fn validate_subscription_google_posts_the_receipt() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        let call = client(&fake).validate_subscription_google(&session, "r\"1", Some(true));
        call.await.unwrap();

        let request = assert_call(
            &fake,
            &session,
            HttpMethod::Post,
            "/v2/iap/subscription/google",
        );
        assert_eq!(
            json_body(&request),
            json!({"receipt": "r\"1", "persist": true})
        );
    }

    #[tokio::test]
    async fn get_subscription_sends_no_body_and_escapes_the_product_id() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({"product_id": "p"})));
        let session = session();

        let got = client(&fake)
            .get_subscription(&session, "com.example.monthly 50%")
            .await
            .unwrap();

        let request = assert_call(
            &fake,
            &session,
            HttpMethod::Get,
            "/v2/iap/subscription/com.example.monthly%2050%25",
        );
        assert!(request.body.is_none());
        assert_eq!(got.product_id, "p");
    }

    #[tokio::test]
    async fn list_subscriptions_omits_absent_keys() {
        let reply = json!({"validated_subscriptions": [{"product_id": "p"}], "cursor": "n"});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();

        let list = client(&fake)
            .list_subscriptions(&session, None, None)
            .await
            .unwrap();

        let request = assert_call(&fake, &session, HttpMethod::Post, "/v2/iap/subscription");
        assert_eq!(json_body(&request), json!({}));
        assert_eq!(list.validated_subscriptions[0].product_id, "p");
        assert_eq!(list.cursor, "n");
    }

    #[tokio::test]
    async fn list_subscriptions_sends_limit_and_cursor() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let call = client(&fake).list_subscriptions(&session(), Some(10), Some("c"));
        call.await.unwrap();

        assert_eq!(
            json_body(&fake.requests()[0]),
            json!({"limit": 10, "cursor": "c"})
        );
    }

    #[tokio::test]
    async fn bad_path_segments_are_rejected_without_a_request() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);

        for segment in ["a/b", ".", ".."] {
            let got = client.get_subscription(&session(), segment).await;
            assert!(matches!(got, Err(Error::InvalidArgument(_))), "{segment}");
            let call = client.validate_subscription(&session(), segment, payload(), None);
            assert!(
                matches!(call.await, Err(Error::InvalidArgument(_))),
                "{segment}"
            );
        }

        assert!(fake.requests().is_empty());
    }

    #[tokio::test]
    async fn validate_subscription_returns_a_provider_401_without_resending() {
        let body = json!({"code": 16, "message": "fakestore: denied"});
        let fake = FakeHttpTransport::new(move |_| json_response(401, body.clone()));

        let err = client(&fake)
            .validate_subscription(&session(), "fakestore", payload(), None)
            .await
            .unwrap_err();

        assert!(matches!(err, Error::Api { status: 401, .. }), "{err:?}");
        assert_eq!(fake.requests().len(), 1);
    }

    #[tokio::test]
    async fn validate_subscription_resends_once_after_the_server_rejects_the_token() {
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let fake = FakeHttpTransport::new(move |request| {
            if path(request) == REFRESH_PATH {
                return json_response(200, refresh_response());
            }
            let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 0 {
                json_response(401, json!({"code": 16, "message": "Auth token invalid"}))
            } else {
                json_response(200, json!({}))
            }
        });

        client(&fake)
            .validate_subscription(&session(), "fakestore", payload(), None)
            .await
            .unwrap();

        assert_eq!(
            paths(&fake),
            [
                "/v2/iap/subscription/fakestore",
                REFRESH_PATH,
                "/v2/iap/subscription/fakestore"
            ]
        );
    }
}
