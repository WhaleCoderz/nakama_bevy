//! Authentication against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error, assert_api_error_message, client, unique};
use nakama_client::{
    AuthOptions, Client, ClientConfig, FacebookImport, GameCenterCredentials, GrpcCode,
};

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn healthcheck_ok() {
    client().healthcheck().await.unwrap();
}

/// The client owns its runtime when the caller has none (e.g. Bevy's task pools).
#[test]
#[ignore = "needs Nakama server: cargo xtask itest"]
fn healthcheck_without_tokio() {
    futures::executor::block_on(client().healthcheck()).unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn device_auth_creates_account() {
    let client = client();
    let id = unique("device");

    let first = client
        .authenticate_device(&id, AuthOptions::default())
        .await
        .unwrap();
    let second = client
        .authenticate_device(&id, AuthOptions::default())
        .await
        .unwrap();

    assert!(first.created());
    assert!(!first.user_id().is_empty());
    assert!(!second.created());
    assert_eq!(second.user_id(), first.user_id());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn email_auth() {
    let email = format!("{}@example.com", unique("email"));
    let session = client()
        .authenticate_email(&email, "password-1234", AuthOptions::default())
        .await
        .unwrap();
    assert!(session.created());
    assert!(!session.user_id().is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn custom_auth() {
    let session = client()
        .authenticate_custom(&unique("custom"), AuthOptions::default())
        .await
        .unwrap();
    assert!(session.created());
    assert!(!session.user_id().is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn create_false_unknown_device_is_not_found() {
    let opts = AuthOptions {
        create: false,
        ..AuthOptions::default()
    };
    let result = client().authenticate_device(&unique("device"), opts).await;
    assert_api_error(result, 404, GrpcCode::NotFound);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn wrong_server_key_is_unauthenticated() {
    let config = ClientConfig {
        server_key: "not-the-server-key".to_owned(),
        ..client().config().clone()
    };
    let result = Client::new(config)
        .unwrap()
        .authenticate_device(&unique("device"), AuthOptions::default())
        .await;
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, "Server key invalid");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn username_roundtrip_non_ascii_and_reserved() {
    let client = client();
    // `&` and `+` mean something in a query string, so they must be encoded.
    let username = unique("joão&a+b");
    let opts = AuthOptions {
        username: Some(username.clone()),
        ..AuthOptions::default()
    };

    let session = client
        .authenticate_device(&unique("device"), opts)
        .await
        .unwrap();
    let account = client.get_account(&session).await.unwrap();

    assert_eq!(account.user.unwrap().username, username);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_apple_rejects_invalid_token() {
    let result = client()
        .authenticate_apple("invalid-apple-token", false, AuthOptions::default())
        .await;
    // The test server has no Apple bundle id configured.
    assert_api_error(result, 400, GrpcCode::FailedPrecondition);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_google_rejects_invalid_token() {
    let result = client()
        .authenticate_google("invalid-google-token", false, AuthOptions::default())
        .await;
    let message = "Could not authenticate Google profile.";
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_facebook_rejects_invalid_token() {
    let result = client()
        .authenticate_facebook(
            "invalid-facebook-token",
            FacebookImport::default(),
            AuthOptions::default(),
        )
        .await;
    let message = "Could not authenticate Facebook profile.";
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_facebook_instant_game_rejects_invalid_token() {
    let result = client()
        .authenticate_facebook_instant_game("invalid-signed-info", AuthOptions::default())
        .await;
    // Unlike the other providers, Nakama 3.42 answers an invalid signature with
    // 500 (DataLoss), not a 4xx.
    assert_api_error(result, 500, GrpcCode::DataLoss);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_game_center_rejects_invalid_token() {
    let creds = GameCenterCredentials {
        player_id: "invalid-player".to_owned(),
        bundle_id: "com.example.invalid".to_owned(),
        timestamp_seconds: 1_700_000_000,
        salt: "invalid-salt".to_owned(),
        signature: "invalid-signature".to_owned(),
        // Not an Apple host, so the server rejects it without fetching.
        public_key_url: "https://example.invalid/key.cer".to_owned(),
    };
    let result = client()
        .authenticate_game_center(creds, AuthOptions::default())
        .await;
    let message = "Could not authenticate GameCenter profile.";
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_steam_rejects_invalid_token() {
    let result = client()
        .authenticate_steam("invalid-steam-token", false, AuthOptions::default())
        .await;
    // The test server has no Steam publisher key configured.
    assert_api_error(result, 400, GrpcCode::FailedPrecondition);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn authenticate_rejects_unconfigured_provider() {
    let result = client()
        .authenticate(
            "unconfigured-provider",
            nakama_client::pbjson_types::Struct::default(),
            AuthOptions::default(),
        )
        .await;
    assert_api_error(result, 404, GrpcCode::NotFound);
}
