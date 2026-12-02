//! Purchase validation (REST).

use super::Client;
use super::refresh::bearer_call_at;
use super::request::{expand_path, path_segment};
use crate::{Error, Session, api, routes};
use serde::Serialize;
use std::future::Future;

/// The body of `POST /v2/iap/purchase/{provider}`. `provider` is in the path,
/// not the body.
#[derive(Serialize)]
struct ValidatePurchaseBody {
    payload: pbjson_types::Struct,
    #[serde(skip_serializing_if = "Option::is_none")]
    persist: Option<bool>,
}

impl Client {
    /// Validates a purchase with a provider registered on the server.
    ///
    /// Nakama answers with `provider` set to the provider's name and `store`
    /// set to the provider's code. The code is not a built-in store, and the
    /// response decodes an unknown enum value to variant 0, so `store` reads
    /// as `AppleAppStore` for a runtime provider. Read `provider`, not
    /// `store`, to tell where a purchase came from.
    ///
    /// `persist` is `None` to send no `persist` key (the server default is
    /// `true`, from the 3.42 source, `server/api_purchase.go`) or `Some(false)`
    /// to validate without storing the purchase. `provider` must not contain
    /// `/` and must not be `.` or `..`: the call fails with
    /// [`Error::InvalidArgument`] and sends no request.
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
            bearer_call_at(&inner, route, &path?, &[], Some(&body), &session).await
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::Error;
    use crate::Session;
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use serde_json::json;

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
}
