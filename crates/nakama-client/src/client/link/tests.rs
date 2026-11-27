use crate::Session;
use crate::client::fixtures::{FAR_FUTURE, assert_request, client};
use crate::client::{FacebookImport, GameCenterCredentials};
use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
use serde_json::json;
use std::sync::Arc;

fn session() -> Session {
    let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
    let refresh = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
    Session::restore(&token, &refresh).unwrap()
}

fn fake() -> Arc<FakeHttpTransport> {
    FakeHttpTransport::new(|_| json_response(200, json!({})))
}

/// Asserts the one request `fake` saw: a Bearer POST to `path`.
fn check(
    fake: &FakeHttpTransport,
    session: &Session,
    path: &str,
    query: &[(&str, &str)],
    body: serde_json::Value,
) {
    let requests = fake.requests();
    assert_eq!(requests.len(), 1);
    let auth = format!("Bearer {}", session.token());
    assert_request(&requests[0], path, query, &auth, body);
}

fn creds() -> GameCenterCredentials {
    GameCenterCredentials {
        player_id: "G:fake-player".into(),
        bundle_id: "com.example.fake".into(),
        timestamp_seconds: 1_700_000_000,
        salt: "fake-salt".into(),
        signature: "fake-signature".into(),
        public_key_url: "https://example.invalid/key.cer".into(),
    }
}

fn creds_body() -> serde_json::Value {
    json!({
        "player_id": "G:fake-player", "bundle_id": "com.example.fake",
        "timestamp_seconds": "1700000000", "salt": "fake-salt",
        "signature": "fake-signature", "public_key_url": "https://example.invalid/key.cer",
    })
}

fn payload() -> pbjson_types::Struct {
    let ticket = pbjson_types::Value {
        kind: Some(pbjson_types::value::Kind::StringValue("fake".into())),
    };
    pbjson_types::Struct {
        fields: [("ticket".to_owned(), ticket)].into(),
    }
}

fn generic_body() -> serde_json::Value {
    json!({"provider": "my_provider", "payload": {"ticket": "fake"}})
}

#[tokio::test]
async fn link_device_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).link_device(&s, "device-0001").await.unwrap();
    check(
        &fake,
        &s,
        "/v2/account/link/device",
        &[],
        json!({"id": "device-0001"}),
    );
}

#[tokio::test]
async fn unlink_device_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .unlink_device(&s, "device-0001")
        .await
        .unwrap();
    check(
        &fake,
        &s,
        "/v2/account/unlink/device",
        &[],
        json!({"id": "device-0001"}),
    );
}

#[tokio::test]
async fn link_custom_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).link_custom(&s, "custom-0001").await.unwrap();
    check(
        &fake,
        &s,
        "/v2/account/link/custom",
        &[],
        json!({"id": "custom-0001"}),
    );
}

#[tokio::test]
async fn unlink_custom_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .unlink_custom(&s, "custom-0001")
        .await
        .unwrap();
    check(
        &fake,
        &s,
        "/v2/account/unlink/custom",
        &[],
        json!({"id": "custom-0001"}),
    );
}

#[tokio::test]
async fn link_email_builds_request() {
    let (fake, s) = (fake(), session());
    let body = json!({"email": "a@example.com", "password": "password-1234"});
    client(&fake)
        .link_email(&s, "a@example.com", "password-1234")
        .await
        .unwrap();
    check(&fake, &s, "/v2/account/link/email", &[], body);
}

#[tokio::test]
async fn unlink_email_builds_request() {
    let (fake, s) = (fake(), session());
    let body = json!({"email": "a@example.com", "password": "password-1234"});
    client(&fake)
        .unlink_email(&s, "a@example.com", "password-1234")
        .await
        .unwrap();
    check(&fake, &s, "/v2/account/unlink/email", &[], body);
}

#[tokio::test]
async fn link_apple_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .link_apple(&s, "fake-token", true)
        .await
        .unwrap();
    check(
        &fake,
        &s,
        "/v2/account/link/apple",
        &[("import_email", "true")],
        json!({"token": "fake-token"}),
    );
}

#[tokio::test]
async fn unlink_apple_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).unlink_apple(&s, "fake-token").await.unwrap();
    check(
        &fake,
        &s,
        "/v2/account/unlink/apple",
        &[],
        json!({"token": "fake-token"}),
    );
}

#[tokio::test]
async fn link_google_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .link_google(&s, "fake-token", false)
        .await
        .unwrap();
    check(
        &fake,
        &s,
        "/v2/account/link/google",
        &[("import_email", "false")],
        json!({"token": "fake-token"}),
    );
}

#[tokio::test]
async fn unlink_google_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).unlink_google(&s, "fake-token").await.unwrap();
    check(
        &fake,
        &s,
        "/v2/account/unlink/google",
        &[],
        json!({"token": "fake-token"}),
    );
}

#[tokio::test]
async fn link_facebook_builds_request() {
    let (fake, s) = (fake(), session());
    let import = FacebookImport {
        friends: false,
        email: true,
    };
    client(&fake)
        .link_facebook(&s, "fake-token", import)
        .await
        .unwrap();
    let path = "/v2/account/link/facebook";
    check(
        &fake,
        &s,
        path,
        &[("sync", "false"), ("import_email", "true")],
        json!({"token": "fake-token"}),
    );
}

#[tokio::test]
async fn unlink_facebook_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .unlink_facebook(&s, "fake-token")
        .await
        .unwrap();
    let path = "/v2/account/unlink/facebook";
    check(&fake, &s, path, &[], json!({"token": "fake-token"}));
}

#[tokio::test]
async fn link_facebook_instant_game_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .link_facebook_instant_game(&s, "fake-info")
        .await
        .unwrap();
    let path = "/v2/account/link/facebookinstantgame";
    check(
        &fake,
        &s,
        path,
        &[],
        json!({"signed_player_info": "fake-info"}),
    );
}

#[tokio::test]
async fn unlink_facebook_instant_game_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .unlink_facebook_instant_game(&s, "fake-info")
        .await
        .unwrap();
    let path = "/v2/account/unlink/facebookinstantgame";
    check(
        &fake,
        &s,
        path,
        &[],
        json!({"signed_player_info": "fake-info"}),
    );
}

#[tokio::test]
async fn link_game_center_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).link_game_center(&s, creds()).await.unwrap();
    check(&fake, &s, "/v2/account/link/gamecenter", &[], creds_body());
}

#[tokio::test]
async fn unlink_game_center_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).unlink_game_center(&s, creds()).await.unwrap();
    check(
        &fake,
        &s,
        "/v2/account/unlink/gamecenter",
        &[],
        creds_body(),
    );
}

#[tokio::test]
async fn link_steam_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .link_steam(&s, "fake-token", true)
        .await
        .unwrap();
    let body = json!({"account": {"token": "fake-token"}, "sync": true});
    check(&fake, &s, "/v2/account/link/steam", &[], body);
}

#[tokio::test]
async fn unlink_steam_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake).unlink_steam(&s, "fake-token").await.unwrap();
    check(
        &fake,
        &s,
        "/v2/account/unlink/steam",
        &[],
        json!({"token": "fake-token"}),
    );
}

#[tokio::test]
async fn link_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .link(&s, "my_provider", payload())
        .await
        .unwrap();
    check(&fake, &s, "/v2/account/link", &[], generic_body());
}

#[tokio::test]
async fn unlink_builds_request() {
    let (fake, s) = (fake(), session());
    client(&fake)
        .unlink(&s, "my_provider", payload())
        .await
        .unwrap();
    check(&fake, &s, "/v2/account/unlink", &[], generic_body());
}
