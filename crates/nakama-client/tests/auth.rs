//! Authentication against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{client, unique};
use nakama_client::{AuthOptions, Client, ClientConfig, Error, GrpcCode};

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
    let err = client()
        .authenticate_device(&unique("device"), opts)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            Error::Api {
                code: GrpcCode::NotFound,
                ..
            }
        ),
        "got {err:?}"
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn wrong_server_key_is_unauthenticated() {
    let config = ClientConfig {
        server_key: "not-the-server-key".to_owned(),
        ..client().config().clone()
    };
    let err = Client::new(config)
        .unwrap()
        .authenticate_device(&unique("device"), AuthOptions::default())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::Api { status: 401, .. }), "got {err:?}");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn username_roundtrip_non_ascii() {
    let client = client();
    let username = unique("joão");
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
