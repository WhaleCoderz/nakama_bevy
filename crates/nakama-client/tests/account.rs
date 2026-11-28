//! Account and session endpoints against a live Nakama server; run with
//! `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, device_session, unique};
use nakama_client::{AuthOptions, Error, GrpcCode, api};
use std::collections::HashMap;

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn get_account_has_device() {
    let client = client();
    let id = unique("device");
    let session = client
        .authenticate_device(&id, AuthOptions::default())
        .await
        .unwrap();

    let account = client.get_account(&session).await.unwrap();

    assert_eq!(account.devices[0].id, id);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn refresh_returns_new_token() {
    let client = client();
    let session = device_session(&client).await;
    let old_token = session.token();
    // Nakama 3.42 re-signs with the same token id and issue time, so a refresh
    // within the same second only yields a different token if the vars change.
    let vars = HashMap::from([("level".to_owned(), "2".to_owned())]);

    let refreshed = client.session_refresh(&session, vars).await.unwrap();

    assert_ne!(refreshed.token(), old_token);
    assert_eq!(session.token(), refreshed.token());
    assert_eq!(session.vars()["level"], "2");
    client.get_account(&refreshed).await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn logout_invalidates_refresh() {
    let client = client();
    let session = device_session(&client).await;

    client.session_logout(&session).await.unwrap();
    let result = client.session_refresh(&session, HashMap::new()).await;

    let message = "Refresh token invalid or expired.";
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn update_account_changes_display_name() {
    let client = client();
    let session = device_session(&client).await;
    let update = api::UpdateAccountRequest {
        display_name: Some("Fake Display".to_owned().into()),
        ..Default::default()
    };

    client.update_account(&session, update).await.unwrap();

    let account = client.get_account(&session).await.unwrap();
    assert_eq!(account.user.unwrap().display_name, "Fake Display");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn get_users_by_id_and_username() {
    let client = client();
    let first = device_session(&client).await;
    let second = device_session(&client).await;
    let first_id = first.user_id();
    let second_id = second.user_id();
    let second_name = client
        .get_account(&second)
        .await
        .unwrap()
        .user
        .unwrap()
        .username;

    let users = client
        .get_users(&first, &[first_id.as_str()], &[second_name.as_str()], &[])
        .await
        .unwrap()
        .users;

    let mut ids: Vec<_> = users.iter().map(|user| user.id.as_str()).collect();
    ids.sort_unstable();
    let mut expected = [first_id.as_str(), second_id.as_str()];
    expected.sort_unstable();
    assert_eq!(ids, expected);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_account_then_get_account_fails() {
    let client = client();
    let session = device_session(&client).await;

    client.delete_account(&session).await.unwrap();
    let result = client.get_account(&session).await;

    // Nakama 3.42 records the delete to the second. A token issued in an
    // earlier second is then rejected, and the refresh-and-retry fails too:
    // 401. A token issued in the same second stays valid: 404.
    match result {
        Err(Error::Api { status: 401, .. }) => assert_api_error_message(
            result,
            401,
            GrpcCode::Unauthenticated,
            "Refresh token invalid or expired.",
        ),
        other => assert_api_error_message(other, 404, GrpcCode::NotFound, "Account not found."),
    }
}
