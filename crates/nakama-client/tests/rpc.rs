//! REST RPC against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, device_session};
use nakama_client::{GrpcCode, HttpKey};

/// The server's default `runtime.http_key`: the test server sets none.
const DEFAULT_KEY: &str = "defaulthttpkey";
const ECHO: &str = "clientrpc.rpc";

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rpc_echoes_through_the_session() {
    let client = client();
    let session = device_session(&client).await;

    let rpc = client
        .rpc(&session, ECHO, Some(r#"{"hello":"world"}"#))
        .await
        .unwrap();

    assert_eq!(rpc.payload, r#"{"hello":"world"}"#);

    let upper = client
        .rpc(&session, &ECHO.to_uppercase(), Some(r#"{"hello":"world"}"#))
        .await
        .unwrap();
    assert_eq!(upper.payload, r#"{"hello":"world"}"#);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rpc_echoes_through_the_http_key() {
    let key = HttpKey::new(DEFAULT_KEY);

    let rpc = client()
        .rpc_with_http_key(&key, ECHO, Some(r#"{"hello":"world"}"#))
        .await
        .unwrap();

    assert_eq!(rpc.payload, r#"{"hello":"world"}"#);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn bad_http_keys_are_rejected() {
    let client = client();

    for key in ["wrong", ""] {
        let result = client
            .rpc_with_http_key(&HttpKey::new(key), ECHO, Some("{}"))
            .await;

        assert_api_error_message(result, 401, GrpcCode::Unauthenticated, "HTTP key invalid");
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn none_payload_reaches_the_function() {
    let client = client();
    let session = device_session(&client).await;

    let rpc = client.rpc(&session, ECHO, None).await.unwrap();

    assert_eq!(rpc.payload, "");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn payload_escaping_round_trips() {
    let client = client();
    let session = device_session(&client).await;
    let payload = "{\"msg\":\"olá \\\"mundo\\\"\\\\\\n\"}";

    let rpc = client.rpc(&session, ECHO, Some(payload)).await.unwrap();

    assert_eq!(rpc.payload, payload);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn rpc_errors_surface_as_api_errors() {
    let client = client();
    let session = device_session(&client).await;

    let failed = client
        .rpc(&session, "clientrpc.rpc_error", Some("{}"))
        .await;
    let unknown = client.rpc(&session, "no.such.function", Some("{}")).await;

    assert_api_error_message(
        failed,
        500,
        GrpcCode::Internal,
        "rpc_error: intentional error for testing",
    );
    assert_api_error_message(unknown, 404, GrpcCode::NotFound, "RPC function not found");
}
