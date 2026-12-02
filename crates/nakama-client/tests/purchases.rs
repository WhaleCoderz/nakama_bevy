//! Generic purchase validation against a live Nakama server and its
//! `fakestore` provider; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, device_session, fake_payload, unique};
use nakama_client::api::{StoreEnvironment, StoreProvider, ValidateIapPurchaseResponse};
use nakama_client::{Client, Error, GrpcCode, Session};
use serde_json::json;
use std::future::Future;

fn purchase(transaction: &str, product: &str) -> serde_json::Value {
    json!({"transaction_id": transaction, "product_id": product})
}

fn validate_fake(
    client: &Client,
    session: &Session,
    sent: &serde_json::Value,
    persist: Option<bool>,
) -> impl Future<Output = Result<ValidateIapPurchaseResponse, Error>> + Send + use<> {
    client.validate_purchase(session, "fakestore", fake_payload(sent.clone()), persist)
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_purchase_is_validated() {
    let client = client();
    let session = device_session(&client).await;
    let mut sent = purchase(&unique("tx"), &unique("product"));
    sent["meta"] = json!({"tags": ["a", "b"], "gift": true, "note": null});

    let response = client
        .validate_purchase(&session, "fakestore", fake_payload(sent.clone()), None)
        .await
        .unwrap();

    assert_eq!(response.purchase.len(), 1);
    let got = &response.purchase[0];
    assert_eq!(got.transaction_id, sent["transaction_id"]);
    assert_eq!(got.product_id, sent["product_id"]);
    assert_eq!(got.user_id, session.user_id());
    assert_eq!(got.provider, "fakestore");
    assert_eq!(got.environment(), StoreEnvironment::Sandbox);
    assert!(!got.seen_before);
    let echoed: serde_json::Value = serde_json::from_str(&got.provider_response).unwrap();
    assert_eq!(echoed, sent);
    // The wire carries 100, the provider code; the client decodes it to 0.
    assert_eq!(got.store, 0, "decoded store value");
    assert_eq!(got.store(), StoreProvider::AppleAppStore);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_replay_is_seen() {
    let client = client();
    let session = device_session(&client).await;
    let sent = purchase(&unique("tx"), &unique("product"));
    let validate = |persist| validate_fake(&client, &session, &sent, persist);

    let first = validate(None).await.unwrap();
    let second = validate(None).await.unwrap();
    assert!(!first.purchase[0].seen_before);
    assert!(second.purchase[0].seen_before);

    let sent = purchase(&unique("tx"), &unique("product"));
    let validate = |persist| validate_fake(&client, &session, &sent, persist);
    let unsaved = validate(Some(false)).await.unwrap();
    let saved = validate(None).await.unwrap();
    assert!(!unsaved.purchase[0].seen_before);
    assert!(!saved.purchase[0].seen_before);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_needs_its_fields() {
    let client = client();
    let session = device_session(&client).await;
    let missing_tx = json!({"product_id": unique("product")});
    let missing_product = json!({"transaction_id": unique("tx")});

    let result = client
        .validate_purchase(&session, "fakestore", fake_payload(missing_tx), None)
        .await;
    assert_api_error_message(
        result,
        400,
        GrpcCode::InvalidArgument,
        "fakestore: transaction_id is required",
    );
    let result = client
        .validate_purchase(&session, "fakestore", fake_payload(missing_product), None)
        .await;
    assert_api_error_message(
        result,
        400,
        GrpcCode::InvalidArgument,
        "fakestore: product_id is required",
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unknown_provider_is_rejected() {
    let client = client();
    let session = device_session(&client).await;

    let result = client
        .validate_purchase(&session, "nostore", fake_payload(json!({})), None)
        .await;

    let message = "IAP provider not found: nostore";
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn generic_provider_edges() {
    let client = client();
    let session = device_session(&client).await;
    let sent = purchase(&unique("tx"), &unique("product"));

    let empty = client
        .validate_purchase(&session, "", fake_payload(sent.clone()), None)
        .await;
    assert_api_error_message(
        empty,
        400,
        GrpcCode::InvalidArgument,
        "Provider cannot be empty.",
    );
    let apple = client
        .validate_purchase(&session, "apple", fake_payload(sent), None)
        .await;
    assert_api_error_message(
        apple,
        400,
        GrpcCode::InvalidArgument,
        "Receipt cannot be empty.",
    );
}

const FAKE: &str = "fake-input-not-a-real-receipt";

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn store_purchases_need_their_inputs() {
    let client = client();
    let session = device_session(&client).await;

    let apple = client.validate_purchase_apple(&session, "", None).await;
    let message = "Receipt cannot be empty.";
    assert_api_error_message(apple, 400, GrpcCode::InvalidArgument, message);
    let samsung = client.validate_purchase_samsung(&session, "", None).await;
    let message = "Purchase ID cannot be empty.";
    assert_api_error_message(samsung, 400, GrpcCode::InvalidArgument, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn store_purchases_need_credentials() {
    let client = client();
    let session = device_session(&client).await;
    let failed = GrpcCode::FailedPrecondition;

    // No `.` in the receipt, so the legacy path runs and no store is called.
    let apple = client.validate_purchase_apple(&session, FAKE, None).await;
    assert_api_error_message(apple, 400, failed, "Apple IAP is not configured.");
    let google = client.validate_purchase_google(&session, FAKE, None).await;
    assert_api_error_message(google, 400, failed, "Google IAP is not configured.");
    let huawei = client.validate_purchase_huawei(&session, FAKE, FAKE, None);
    assert_api_error_message(huawei.await, 400, failed, "Huawei IAP is not configured.");
    let facebook = client.validate_purchase_facebook_instant(&session, FAKE, None);
    let message = "Facebook Instant IAP is not configured.";
    assert_api_error_message(facebook.await, 400, failed, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn store_credentials_are_checked_before_inputs() {
    let client = client();
    let session = device_session(&client).await;
    let failed = GrpcCode::FailedPrecondition;

    let google = client.validate_purchase_google(&session, "", None).await;
    assert_api_error_message(google, 400, failed, "Google IAP is not configured.");
    let huawei = client.validate_purchase_huawei(&session, "", "", None);
    assert_api_error_message(huawei.await, 400, failed, "Huawei IAP is not configured.");
    let facebook = client.validate_purchase_facebook_instant(&session, "", None);
    let message = "Facebook Instant IAP is not configured.";
    assert_api_error_message(facebook.await, 400, failed, message);
}
