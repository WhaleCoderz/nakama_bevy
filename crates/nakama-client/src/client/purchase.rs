//! Purchase validation (REST).

use super::Client;
use super::refresh::{bearer_call, rpc_call_at};
use super::request::{expand_path, path_segment};
use crate::routes::Route;
use crate::{Error, Session, api, routes};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde::ser::{SerializeMap, Serializer};
use std::future::Future;

/// The body of `POST /v2/iap/purchase/{provider}`. `provider` is in the path,
/// not the body.
#[derive(Serialize)]
pub(super) struct ValidatePurchaseBody {
    pub(super) payload: pbjson_types::Struct,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) persist: Option<bool>,
}

/// The body of a store-specific validation: string fields, then `persist`
/// when set. It has no `Debug` impl because the fields are receipts.
struct StoreBody {
    fields: Vec<(&'static str, String)>,
    persist: Option<bool>,
}

impl Serialize for StoreBody {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        for (key, value) in &self.fields {
            map.serialize_entry(key, value)?;
        }
        if let Some(persist) = self.persist {
            map.serialize_entry("persist", &persist)?;
        }
        map.end()
    }
}

impl Client {
    /// Posts a store-specific validation (`fields` as string keys, then
    /// `persist` when set) to `route` and decodes the reply as `T`. Shared
    /// by the purchase and subscription store methods.
    pub(super) fn validate_store<T: DeserializeOwned + Send + 'static>(
        &self,
        session: &Session,
        route: &'static Route,
        fields: Vec<(&'static str, String)>,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<T, Error>> + Send + use<T> {
        let session = session.clone();
        let body = StoreBody { fields, persist };
        self.run(move |inner| async move {
            bearer_call(&inner, route, &[], Some(&body), &session).await
        })
    }

    /// Validates a purchase with a provider registered on the server.
    ///
    /// Nakama answers with `provider` set to the provider's name. On the
    /// wire, `store` carries the provider's code (100 for the test server's
    /// `fakestore`; Nakama 3.42 sends enums as numbers; from the 3.42 source,
    /// `server/core_purchase.go:684`: `Store: api.StoreProvider(provider.storeCode)`).
    /// The client decodes that unknown value to 0, which reads as
    /// `AppleAppStore`, so read `provider`, not `store`, for a runtime
    /// provider. `provider` is empty for the built-in stores; a non-empty
    /// `provider` means `store` cannot be trusted.
    ///
    /// A runtime provider that answers with code 16 (`Unauthenticated`)
    /// becomes a 401, which the client returns as it is: only Nakama's own
    /// `Auth token invalid` 401 refreshes the session and resends the
    /// payload once (`client/refresh.rs`), so a provider's rejection is
    /// never validated twice.
    ///
    /// `persist` is `None` to send no `persist` key (the server default is
    /// `true`, from the 3.42 source, `server/api_purchase.go`) or `Some(false)`
    /// to validate without storing the purchase. `provider` must not contain
    /// `/` and must not be `.` or `..`: the call fails with
    /// [`Error::InvalidArgument`] and sends no request.
    ///
    /// `payload` is a `google.protobuf.Struct`, so its numbers travel as
    /// doubles: send 64-bit ids as strings.
    ///
    /// Pinned against Nakama 3.42 with the test server's `fakestore` provider
    /// (`tests/purchases.rs`):
    /// - A valid payload returns one purchase with the sent `transaction_id`
    ///   and `product_id`, the session user, `provider` `"fakestore"`,
    ///   `environment` sandbox and `seen_before` false. `provider_response`
    ///   is the payload as JSON, as the provider returned it.
    /// - The same transaction again with `persist` `None` returns
    ///   `seen_before` true. With `Some(false)` nothing is stored, so a later
    ///   validation with `None` still has `seen_before` false.
    /// - A payload the provider rejects fails with the provider's own error:
    ///   400 `InvalidArgument` `fakestore: transaction_id is required` (a
    ///   missing `transaction_id`) or `fakestore: product_id is required`.
    ///   The provider's error code (here 3) is the gRPC code.
    /// - An unknown provider: 400 `InvalidArgument`
    ///   `IAP provider not found: nostore`.
    /// - An empty `provider` reaches the generic handler: 400
    ///   `InvalidArgument` `Provider cannot be empty.`
    /// - A `provider` named like a built-in store shares its URL with the
    ///   store-specific route, and the store's handler answers, not the
    ///   generic one. `apple` with a generic payload gets 400
    ///   `InvalidArgument` `Receipt cannot be empty.` Use
    ///   `validate_purchase_apple` and its siblings for the built-in stores.
    ///
    /// From the 3.42 source (`server/core_purchase.go`), a provider that
    /// returns no purchase gets `FailedPrecondition` `Invalid Receipt. No purchases found.`,
    /// and one that returns an empty transaction id gets
    /// `Invalid Receipt. Transaction ID is required.`
    ///
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidatePurchaseAsync`.
    pub fn validate_purchase(
        &self,
        session: &Session,
        provider: &str,
        payload: pbjson_types::Struct,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidateIapPurchaseResponse, Error>> + Send + use<> {
        let session = session.clone();
        let path = path_segment("provider", provider).and_then(|provider| {
            expand_path(routes::VALIDATE_PURCHASE.path, &[("provider", provider)])
        });
        let body = ValidatePurchaseBody { payload, persist };
        self.run(move |inner| async move {
            let route = &routes::VALIDATE_PURCHASE;
            rpc_call_at(&inner, route, &path?, Some(&body), &session).await
        })
    }

    /// Validates an Apple App Store receipt.
    ///
    /// `receipt` is the base64 receipt data or a StoreKit 2 JWS. `persist` is
    /// `None` to send no `persist` key (the server default is `true`) or
    /// `Some(false)` to validate without storing.
    ///
    /// Pinned against Nakama 3.42 (`tests/purchases.rs`), which has no Apple
    /// credentials:
    /// - An empty `receipt` fails with 400 `InvalidArgument`
    ///   `Receipt cannot be empty.` The check is in `server/api_purchase.go`
    ///   and runs before any configuration check.
    /// - A receipt with no `.` fails with 400 `FailedPrecondition`
    ///   `Apple IAP is not configured.`
    ///
    /// From the 3.42 source (`server/core_purchase.go`), a receipt that does
    /// not split into three parts on `.` takes the legacy path, which checks
    /// the configuration before it calls Apple; with a shared secret
    /// configured, it calls Apple's `verifyReceipt`. A receipt with exactly
    /// two dots takes the JWS path instead, and the purchase it returns has
    /// an empty `provider_response` (`server/core_purchase.go:128`).
    ///
    /// The validated purchases are in `validated_purchases`.
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidatePurchaseAppleAsync`.
    pub fn validate_purchase_apple(
        &self,
        session: &Session,
        receipt: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidatePurchaseResponse, Error>> + Send + use<> {
        let fields = vec![("receipt", receipt.to_owned())];
        self.validate_store(session, &routes::VALIDATE_PURCHASE_APPLE, fields, persist)
    }

    /// Validates a Google Play purchase.
    ///
    /// `purchase` is the JSON-encoded Google purchase payload. `persist` is
    /// `None` to send no `persist` key (the server default is `true`) or
    /// `Some(false)` to validate without storing.
    ///
    /// Pinned against Nakama 3.42 (`tests/purchases.rs`), which has no Google
    /// credentials: the configuration is checked before the input, so any
    /// `purchase`, even an empty one, fails with 400 `FailedPrecondition`
    /// `Google IAP is not configured.` From the 3.42 source
    /// (`server/api_purchase.go`), a configured server then rejects an empty
    /// `purchase` with `Purchase cannot be empty.`
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidatePurchaseGoogleAsync`.
    pub fn validate_purchase_google(
        &self,
        session: &Session,
        purchase: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidatePurchaseResponse, Error>> + Send + use<> {
        let fields = vec![("purchase", purchase.to_owned())];
        self.validate_store(session, &routes::VALIDATE_PURCHASE_GOOGLE, fields, persist)
    }

    /// Validates a Huawei AppGallery purchase.
    ///
    /// `purchase` is the JSON-encoded `InAppPurchaseData` and `signature` its
    /// signature. `persist` is `None` to send no `persist` key (the server
    /// default is `true`) or `Some(false)` to validate without storing.
    ///
    /// Pinned against Nakama 3.42 (`tests/purchases.rs`), which has no Huawei
    /// credentials: the configuration is checked first, so any input, even empty,
    /// fails with 400 `FailedPrecondition` `Huawei IAP is not configured.` From
    /// the 3.42 source (`server/api_purchase.go`), a configured server then
    /// checks `Purchase cannot be empty.` and `Signature cannot be empty.`, in
    /// that order.
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidatePurchaseHuaweiAsync`.
    pub fn validate_purchase_huawei(
        &self,
        session: &Session,
        purchase: &str,
        signature: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidatePurchaseResponse, Error>> + Send + use<> {
        let fields = vec![
            ("purchase", purchase.to_owned()),
            ("signature", signature.to_owned()),
        ];
        self.validate_store(session, &routes::VALIDATE_PURCHASE_HUAWEI, fields, persist)
    }

    /// Validates a Samsung Galaxy Store purchase.
    ///
    /// `purchase_id` is the id from the Samsung IAP SDK `PurchaseVo`.
    /// `persist` is `None` to send no `persist` key (the server default is
    /// `true`) or `Some(false)` to validate without storing.
    ///
    /// Pinned against Nakama 3.42 (`tests/purchases.rs`): an empty `purchase_id`
    /// fails with 400 `InvalidArgument` `Purchase ID cannot be empty.` Nothing
    /// else is pinned live. From the 3.42 source (`server/core_purchase.go`),
    /// Samsung has no configuration check, so any non-empty `purchase_id` makes
    /// the server call Samsung.
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidatePurchaseSamsungAsync`.
    pub fn validate_purchase_samsung(
        &self,
        session: &Session,
        purchase_id: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidatePurchaseResponse, Error>> + Send + use<> {
        let fields = vec![("purchase_id", purchase_id.to_owned())];
        self.validate_store(session, &routes::VALIDATE_PURCHASE_SAMSUNG, fields, persist)
    }

    /// Validates a Facebook Instant Games purchase.
    ///
    /// `signed_request` is the base64 `signedRequest` receipt payload.
    /// `persist` is `None` to send no `persist` key (the server default is
    /// `true`) or `Some(false)` to validate without storing.
    ///
    /// Pinned against Nakama 3.42 (`tests/purchases.rs`), which has no Facebook
    /// Instant credentials: the configuration is checked before the input, so
    /// any `signed_request`, even an empty one, fails with 400
    /// `FailedPrecondition` `Facebook Instant IAP is not configured.` From the
    /// 3.42 source (`server/api_purchase.go`), a configured server then rejects
    /// an empty one with `SignedRequest cannot be empty.`
    /// nakama-cpp has no counterpart. This mirrors nakama-dotnet's
    /// `ValidatePurchaseFacebookInstantAsync`.
    pub fn validate_purchase_facebook_instant(
        &self,
        session: &Session,
        signed_request: &str,
        persist: Option<bool>,
    ) -> impl Future<Output = Result<api::ValidatePurchaseResponse, Error>> + Send + use<> {
        let fields = vec![("signed_request", signed_request.to_owned())];
        let route = &routes::VALIDATE_PURCHASE_FACEBOOK_INSTANT;
        self.validate_store(session, route, fields, persist)
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::Session;
    use crate::api;
    use crate::client::fixtures::{
        FAR_FUTURE, REFRESH_PATH, client, header, json_body, path, paths, refresh_response,
    };
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use serde_json::json;

    type StoreCall = std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<api::ValidatePurchaseResponse, Error>> + Send>,
    >;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    fn payload() -> pbjson_types::Struct {
        let value = json!({"transaction_id": "t1"});
        serde_json::from_value(value).unwrap()
    }

    #[tokio::test]
    async fn validate_purchase_posts_to_the_provider_path() {
        let reply = json!({"purchase": [
            {"transaction_id": "t1", "provider": "fakestore", "seen_before": true}
        ]});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();

        let response = client(&fake)
            .validate_purchase(&session, "fakestore", payload(), None)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Post);
        assert!(
            request.url.ends_with("/v2/iap/purchase/fakestore"),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(format!("Bearer {}", session.token()).as_str())
        );
        assert_eq!(
            json_body(request),
            json!({"payload": {"transaction_id": "t1"}})
        );
        assert_eq!(response.purchase[0].transaction_id, "t1");
        assert_eq!(response.purchase[0].provider, "fakestore");
        assert!(response.purchase[0].seen_before);
    }

    #[tokio::test]
    async fn validate_purchase_sends_persist_false() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let call = client(&fake).validate_purchase(&session(), "fakestore", payload(), Some(false));
        call.await.unwrap();

        assert_eq!(
            json_body(&fake.requests()[0]),
            json!({"payload": {"transaction_id": "t1"}, "persist": false})
        );
    }

    async fn call_store(
        path: &str,
        call: impl FnOnce(&crate::Client, &Session) -> StoreCall,
    ) -> (crate::transport::HttpRequest, api::ValidatePurchaseResponse) {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();
        let response = call(&client(&fake), &session).await.unwrap();
        let request = fake.requests().remove(0);
        assert_eq!(request.method, HttpMethod::Post);
        assert!(request.url.ends_with(path), "{}", request.url);
        assert_eq!(
            header(&request, "Authorization"),
            Some(format!("Bearer {}", session.token()).as_str())
        );
        (request, response)
    }

    #[tokio::test]
    async fn validate_purchase_apple_posts_the_receipt() {
        let (request, _) = call_store("/v2/iap/purchase/apple", |c, s| {
            Box::pin(c.validate_purchase_apple(s, "r1", None))
        })
        .await;
        assert_eq!(json_body(&request), json!({"receipt": "r1"}));
    }

    #[tokio::test]
    async fn apple_receipt_is_sent_escaped() {
        let receipt = "olá \"r\"\\\n";
        let (request, _) = call_store("/v2/iap/purchase/apple", |c, s| {
            Box::pin(c.validate_purchase_apple(s, receipt, None))
        })
        .await;
        assert_eq!(json_body(&request)["receipt"], receipt);
    }

    #[tokio::test]
    async fn validate_purchase_google_posts_the_purchase() {
        let (request, _) = call_store("/v2/iap/purchase/google", |c, s| {
            Box::pin(c.validate_purchase_google(s, "{\"a\":1}", Some(true)))
        })
        .await;
        assert_eq!(
            json_body(&request),
            json!({"purchase": "{\"a\":1}", "persist": true})
        );
    }

    #[tokio::test]
    async fn validate_purchase_huawei_posts_purchase_and_signature() {
        let (request, _) = call_store("/v2/iap/purchase/huawei", |c, s| {
            Box::pin(c.validate_purchase_huawei(s, "p", "sig", Some(false)))
        })
        .await;
        assert_eq!(
            json_body(&request),
            json!({"purchase": "p", "signature": "sig", "persist": false})
        );
    }

    #[tokio::test]
    async fn validate_purchase_samsung_posts_the_purchase_id() {
        let (request, _) = call_store("/v2/iap/purchase/samsung", |c, s| {
            Box::pin(c.validate_purchase_samsung(s, "id1", None))
        })
        .await;
        assert_eq!(json_body(&request), json!({"purchase_id": "id1"}));
    }

    #[tokio::test]
    async fn validate_purchase_facebook_instant_posts_the_signed_request() {
        let (request, _) = call_store("/v2/iap/purchase/facebookinstant", |c, s| {
            Box::pin(c.validate_purchase_facebook_instant(s, "sr", None))
        })
        .await;
        assert_eq!(json_body(&request), json!({"signed_request": "sr"}));
    }

    #[tokio::test]
    async fn store_validation_decodes_validated_purchases() {
        let reply = json!({"validated_purchases": [
            {"transaction_id": "t", "store": "GOOGLE_PLAY_STORE"}
        ]});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));

        let response = client(&fake)
            .validate_purchase_google(&session(), "p", None)
            .await
            .unwrap();

        assert_eq!(response.validated_purchases[0].transaction_id, "t");
        assert_eq!(
            response.validated_purchases[0].store,
            api::StoreProvider::GooglePlayStore as i32
        );
    }

    #[tokio::test]
    async fn validate_purchase_rejects_a_bad_provider_segment() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);

        for provider in ["a/b", ".", ".."] {
            let result = client
                .validate_purchase(&session(), provider, payload(), None)
                .await;
            assert!(
                matches!(result, Err(Error::InvalidArgument(_))),
                "{provider}"
            );
        }

        assert!(fake.requests().is_empty());
    }

    #[tokio::test]
    async fn validate_purchase_returns_a_provider_401_without_resending() {
        let body = json!({"code": 16, "message": "fakestore: denied"});
        let fake = FakeHttpTransport::new(move |_| json_response(401, body.clone()));

        let err = client(&fake)
            .validate_purchase(&session(), "fakestore", payload(), None)
            .await
            .unwrap_err();

        assert!(matches!(err, Error::Api { status: 401, .. }), "{err:?}");
        assert_eq!(fake.requests().len(), 1);
    }

    #[tokio::test]
    async fn validate_purchase_resends_once_after_the_server_rejects_the_token() {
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
            .validate_purchase(&session(), "fakestore", payload(), None)
            .await
            .unwrap();

        assert_eq!(
            paths(&fake),
            [
                "/v2/iap/purchase/fakestore",
                REFRESH_PATH,
                "/v2/iap/purchase/fakestore"
            ]
        );
    }
}
