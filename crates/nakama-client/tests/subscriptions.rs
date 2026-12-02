//! Subscription validation, lookup and listing against a live Nakama server
//! and its `fakestore` provider; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, device_session, fake_payload, unique};
use nakama_client::api::ValidatedSubscription;
use nakama_client::{Client, GrpcCode, Session};
use serde_json::json;

const NOT_FOUND: &str = "subscription not found";
const FAKE: &str = "fake-input-not-a-real-receipt";

fn subscription(original: &str, product: &str, expiry_seconds: i64) -> serde_json::Value {
    json!({
        "original_transaction_id": original,
        "product_id": product,
        "expiry_seconds": expiry_seconds,
    })
}

async fn validate(
    client: &Client,
    session: &Session,
    sent: &serde_json::Value,
    persist: Option<bool>,
) -> ValidatedSubscription {
    let response = client
        .validate_subscription(session, "fakestore", fake_payload(sent.clone()), persist)
        .await
        .unwrap();
    response.subscription.expect("a validated subscription")
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_subscription_round_trip() {
    let client = client();
    let session = device_session(&client).await;
    let sent = subscription(&unique("orig"), &unique("product"), 3600);

    let validated = validate(&client, &session, &sent, None).await;

    assert!(validated.active);
    assert_eq!(validated.provider, "fakestore");
    assert_eq!(validated.user_id, session.user_id());
    assert_eq!(
        validated.original_transaction_id,
        sent["original_transaction_id"]
    );
    assert_eq!(validated.product_id, sent["product_id"]);
    // The wire carries 100, the provider code; the client decodes it to 0.
    assert_eq!(validated.store, 0, "decoded store value");
    let product = validated.product_id.clone();
    let got = client.get_subscription(&session, &product).await.unwrap();
    assert_eq!(
        got.original_transaction_id,
        validated.original_transaction_id
    );
    assert_eq!(got.product_id, product);
    assert!(got.active);
    let list = client
        .list_subscriptions(&session, None, None)
        .await
        .unwrap();
    assert_eq!(list.validated_subscriptions.len(), 1);
    assert_eq!(list.validated_subscriptions[0].product_id, product);
    // A stored subscription's `provider_response` is a JSON string that
    // holds the store's JSON (the provider returns the payload as JSON).
    let outer: String = serde_json::from_str(&got.provider_response).unwrap();
    let inner: serde_json::Value = serde_json::from_str(&outer).unwrap();
    assert_eq!(inner["product_id"], sent["product_id"]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn expired_subscription_is_inactive() {
    let client = client();
    let session = device_session(&client).await;
    let sent = subscription(&unique("orig"), &unique("product"), -60);

    let validated = validate(&client, &session, &sent, None).await;

    assert!(!validated.active);
    let list = client
        .list_subscriptions(&session, None, None)
        .await
        .unwrap();
    assert_eq!(list.validated_subscriptions.len(), 1);
    assert!(!list.validated_subscriptions[0].active);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unpersisted_subscription_is_not_stored() {
    let client = client();
    let session = device_session(&client).await;
    let sent = subscription(&unique("orig"), &unique("product"), 3600);

    let validated = validate(&client, &session, &sent, Some(false)).await;

    assert!(validated.active);
    let got = client
        .get_subscription(&session, &validated.product_id)
        .await;
    assert_api_error_message(got, 404, GrpcCode::NotFound, NOT_FOUND);
    let list = client
        .list_subscriptions(&session, None, None)
        .await
        .unwrap();
    assert!(list.validated_subscriptions.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unknown_product_is_not_found() {
    let client = client();
    let session = device_session(&client).await;

    let got = client.get_subscription(&session, &unique("product")).await;

    assert_api_error_message(got, 404, GrpcCode::NotFound, NOT_FOUND);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_subscriptions_pages() {
    let client = client();
    let session = device_session(&client).await;
    let mut products = Vec::new();
    for _ in 0..3 {
        let sent = subscription(&unique("orig"), &unique("product"), 3600);
        products.push(validate(&client, &session, &sent, None).await.product_id);
    }

    let first = client
        .list_subscriptions(&session, Some(2), None)
        .await
        .unwrap();
    assert_eq!(first.validated_subscriptions.len(), 2);
    assert!(!first.cursor.is_empty());
    let second = client
        .list_subscriptions(&session, Some(2), Some(&first.cursor))
        .await
        .unwrap();
    assert_eq!(second.validated_subscriptions.len(), 1);

    let mut seen: Vec<_> = first
        .validated_subscriptions
        .iter()
        .chain(&second.validated_subscriptions)
        .map(|subscription| subscription.product_id.clone())
        .collect();
    seen.sort();
    products.sort();
    assert_eq!(seen, products);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_limit_is_bounded() {
    let client = client();
    let session = device_session(&client).await;
    // The 3.42 text says 1000 while the check enforces 100.
    let message = "Invalid limit - limit must be between 1 and 1000.";

    for limit in [0, 101] {
        let list = client.list_subscriptions(&session, Some(limit), None).await;
        assert_api_error_message(list, 400, GrpcCode::InvalidArgument, message);
    }
    client
        .list_subscriptions(&session, Some(100), None)
        .await
        .unwrap();
    client
        .list_subscriptions(&session, Some(1), None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn store_subscriptions_check_input_then_credentials() {
    let client = client();
    let session = device_session(&client).await;
    let failed = GrpcCode::FailedPrecondition;

    // Apple checks the receipt first, then (no `.`: legacy path) the config.
    let apple = client.validate_subscription_apple(&session, "", None).await;
    let message = "Receipt cannot be empty.";
    assert_api_error_message(apple, 400, GrpcCode::InvalidArgument, message);
    let apple = client
        .validate_subscription_apple(&session, FAKE, None)
        .await;
    assert_api_error_message(apple, 400, failed, "Apple IAP is not configured.");
    // Google checks the config first, so an empty receipt gets it too.
    for receipt in ["", FAKE] {
        let google = client.validate_subscription_google(&session, receipt, None);
        assert_api_error_message(google.await, 400, failed, "Google IAP is not configured.");
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn generic_subscription_edges() {
    let client = client();
    let session = device_session(&client).await;
    let sent = subscription(&unique("orig"), &unique("product"), 3600);
    let invalid = GrpcCode::InvalidArgument;

    let unknown = client
        .validate_subscription(&session, "nostore", fake_payload(sent.clone()), None)
        .await;
    assert_api_error_message(unknown, 400, invalid, "IAP provider not found: nostore");
    let empty = client
        .validate_subscription(&session, "", fake_payload(sent.clone()), None)
        .await;
    assert_api_error_message(empty, 400, invalid, "Provider cannot be empty.");
    let apple = client
        .validate_subscription(&session, "apple", fake_payload(sent), None)
        .await;
    assert_api_error_message(apple, 400, invalid, "Receipt cannot be empty.");
    let get = client.get_subscription(&session, "").await;
    assert_api_error_message(get, 404, GrpcCode::NotFound, NOT_FOUND);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_rejects_a_payload_without_original_transaction_id() {
    let client = client();
    let session = device_session(&client).await;
    let sent = json!({"product_id": unique("product"), "expiry_seconds": 3600});

    let got = client
        .validate_subscription(&session, "fakestore", fake_payload(sent), None)
        .await;

    let message = "fakestore: original_transaction_id is required";
    assert_api_error_message(got, 400, GrpcCode::InvalidArgument, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn malformed_list_cursor_is_an_unknown_error() {
    let client = client();
    let session = device_session(&client).await;

    let list = client
        .list_subscriptions(&session, None, Some("not-a-cursor"))
        .await;

    let message = "subscriptions list cursor invalid";
    assert_api_error_message(list, 500, GrpcCode::Unknown, message);
}
