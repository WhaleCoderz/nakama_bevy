//! Generic purchase validation against a live Nakama server and its
//! `fakestore` provider; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, device_session, fake_payload, unique};
use nakama_client::GrpcCode;
use nakama_client::api::{StoreEnvironment, StoreProvider};
use serde_json::json;

fn purchase(transaction: &str, product: &str) -> serde_json::Value {
    json!({"transaction_id": transaction, "product_id": product})
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_purchase_is_validated() {
    let client = client();
    let session = device_session(&client).await;
    let sent = purchase(&unique("tx"), &unique("product"));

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
    println!("store decodes to {:?} ({})", got.store(), got.store);
    assert_eq!(got.store(), StoreProvider::AppleAppStore);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn fakestore_replay_is_seen() {
    let client = client();
    let session = device_session(&client).await;
    let sent = purchase(&unique("tx"), &unique("product"));
    let validate = |persist| {
        client.validate_purchase(&session, "fakestore", fake_payload(sent.clone()), persist)
    };

    let first = validate(None).await.unwrap();
    let second = validate(None).await.unwrap();
    assert!(!first.purchase[0].seen_before);
    assert!(second.purchase[0].seen_before);

    let sent = purchase(&unique("tx"), &unique("product"));
    let validate = |persist| {
        client.validate_purchase(&session, "fakestore", fake_payload(sent.clone()), persist)
    };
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
