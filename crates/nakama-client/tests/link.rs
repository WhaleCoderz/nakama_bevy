//! Link and unlink against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{assert_rejected, assert_rejected_with, client, device_session, unique};
use nakama_client::{Error, FacebookImport, GameCenterCredentials, GrpcCode};

/// Unlike authenticate (500 DataLoss), Nakama 3.42's link answers an invalid
/// Facebook Instant Game signature with 401 Unauthenticated.
fn assert_unauthenticated(result: Result<(), Error>) {
    assert!(
        matches!(
            result,
            Err(Error::Api {
                status: 401,
                code: GrpcCode::Unauthenticated,
                ..
            })
        ),
        "got {result:?}"
    );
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

    assert!(matches!(result, Err(Error::Api { .. })), "got {result:?}");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_apple_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_apple(&session, "invalid-apple-token", false)
        .await;
    assert_rejected(result);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_google_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_google(&session, "invalid-google-token", false)
        .await;
    assert_rejected(result);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_facebook_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_facebook(
            &session,
            "invalid-facebook-token",
            FacebookImport::default(),
        )
        .await;
    assert_rejected(result);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_facebook_instant_game_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_facebook_instant_game(&session, "invalid-signed-info")
        .await;
    assert_unauthenticated(result);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_game_center_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let creds = GameCenterCredentials {
        player_id: "invalid-player".to_owned(),
        bundle_id: "com.example.invalid".to_owned(),
        timestamp_seconds: 1_700_000_000,
        salt: "invalid-salt".to_owned(),
        signature: "invalid-signature".to_owned(),
        // Not an Apple host, so the server rejects it without fetching.
        public_key_url: "https://example.invalid/key.cer".to_owned(),
    };
    assert_rejected(client.link_game_center(&session, creds).await);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_steam_rejects_invalid_token() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link_steam(&session, "invalid-steam-token", false)
        .await;
    assert_rejected(result);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn link_rejects_unconfigured_provider() {
    let client = client();
    let session = device_session(&client).await;
    let result = client
        .link(
            &session,
            "unconfigured-provider",
            nakama_client::pbjson_types::Struct::default(),
        )
        .await;
    assert_rejected_with(result, 400..500);
}
