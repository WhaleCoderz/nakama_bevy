//! Account and session endpoints against a live Nakama server; run with
//! `cargo xtask itest`.

mod common;

use common::{client, device_session, unique};
use nakama_client::{AuthOptions, Error};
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
    let err = client
        .session_refresh(&session, HashMap::new())
        .await
        .unwrap_err();

    assert!(matches!(err, Error::Api { .. }), "got {err:?}");
}
