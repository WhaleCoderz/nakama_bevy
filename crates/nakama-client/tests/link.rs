//! Link and unlink against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error, assert_credential_rejected, client, device_session, unique};
use nakama_client::pbjson_types::Struct;
use nakama_client::{FacebookImport, GameCenterCredentials, GrpcCode};

/// Game Center credentials the server rejects without fetching anything.
fn invalid_game_center() -> GameCenterCredentials {
    GameCenterCredentials {
        player_id: "invalid-player".to_owned(),
        bundle_id: "com.example.invalid".to_owned(),
        timestamp_seconds: 1_700_000_000,
        salt: "invalid-salt".to_owned(),
        signature: "invalid-signature".to_owned(),
        // Not an Apple host, so the server rejects it without fetching.
        public_key_url: "https://example.invalid/key.cer".to_owned(),
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_and_unlink_custom_roundtrip() {
    let client = client();
    let session = device_session(&client).await;
    let id = unique("custom");

    client.link_custom(&session, &id).await.unwrap();
    assert_eq!(client.get_account(&session).await.unwrap().custom_id, id);

    client.unlink_custom(&session, &id).await.unwrap();
    assert_eq!(client.get_account(&session).await.unwrap().custom_id, "");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_and_unlink_email_roundtrip() {
    let client = client();
    let session = device_session(&client).await;
    let email = format!("{}@example.com", unique("email"));

    client
        .link_email(&session, &email, "password-1234")
        .await
        .unwrap();
    assert_eq!(client.get_account(&session).await.unwrap().email, email);

    client
        .unlink_email(&session, &email, "password-1234")
        .await
        .unwrap();
    assert_eq!(client.get_account(&session).await.unwrap().email, "");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_second_device_then_unlink() {
    let client = client();
    let session = device_session(&client).await;
    let second = unique("device");

    client.link_device(&session, &second).await.unwrap();
    let devices = client.get_account(&session).await.unwrap().devices;
    assert!(devices.iter().any(|device| device.id == second));

    client.unlink_device(&session, &second).await.unwrap();
    let devices = client.get_account(&session).await.unwrap().devices;
    assert!(devices.iter().all(|device| device.id != second));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_last_identity_is_rejected() {
    let client = client();
    let id = unique("device");
    let session = client
        .authenticate_device(&id, nakama_client::AuthOptions::default())
        .await
        .unwrap();

    let result = client.unlink_device(&session, &id).await;

    assert_api_error(result, 403, GrpcCode::PermissionDenied);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_apple_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_apple(&session, "invalid-apple-token", false)
        .await;
    // The test server has no Apple bundle id configured.
    assert_api_error(result, 400, GrpcCode::FailedPrecondition);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_apple_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client.unlink_apple(&session, "invalid-apple-token").await;
    let message = "Could not authenticate Apple profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_google_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .link_google(&session, "invalid-google-token", false)
        .await;
    let message = "Could not authenticate Google profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_google_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client.unlink_google(&session, "invalid-google-token").await;
    let message = "Could not authenticate Google profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_facebook_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .link_facebook(
            &session,
            "invalid-facebook-token",
            FacebookImport::default(),
        )
        .await;
    let message = "Could not authenticate Facebook profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_facebook_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .unlink_facebook(&session, "invalid-facebook-token")
        .await;
    let message = "Could not authenticate Facebook profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

/// Unlike authenticate (500 DataLoss), Nakama 3.42's link answers an invalid
/// Facebook Instant Game signature with 401 Unauthenticated.
#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_facebook_instant_game_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .link_facebook_instant_game(&session, "invalid-signed-info")
        .await;
    let message = "Could not authenticate Facebook Instant Game profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_facebook_instant_game_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .unlink_facebook_instant_game(&session, "invalid-signed-info")
        .await;
    let message = "Could not authenticate Facebook Instant Game profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_game_center_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .link_game_center(&session, invalid_game_center())
        .await;
    let message = "Could not authenticate GameCenter profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_game_center_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client
        .unlink_game_center(&session, invalid_game_center())
        .await;
    let message = "Could not authenticate GameCenter profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_steam_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_steam(&session, "invalid-steam-token", false)
        .await;
    // The test server has no Steam publisher key configured. A wrongly shaped
    // body would get 400 InvalidArgument "Steam access token is required.".
    assert_api_error(result, 400, GrpcCode::FailedPrecondition);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_steam_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    let result = client.unlink_steam(&session, "invalid-steam-token").await;
    let message = "Could not authenticate Steam profile.";
    assert_credential_rejected(result, message, &mut refreshed);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_rejects_unconfigured_provider() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link(&session, "unconfigured-provider", Struct::default())
        .await;
    assert_api_error(result, 404, GrpcCode::NotFound);
}

/// Nakama 3.42 answers an unknown provider on unlink as it does a last
/// identity: 403 PermissionDenied.
#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unlink_rejects_unconfigured_provider() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .unlink(&session, "unconfigured-provider", Struct::default())
        .await;
    assert_api_error(result, 403, GrpcCode::PermissionDenied);
}
