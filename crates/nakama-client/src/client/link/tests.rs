use crate::client::fixtures::{
    FAR_FUTURE, REFRESH_PATH, assert_request, client, header, path, paths, refresh_response,
    session_expiring_in,
};
use crate::client::{Client, FacebookImport, GameCenterCredentials};
use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
use crate::{Error, Session};
use serde_json::json;
use std::future::Future;
use std::pin::Pin;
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

/// A pending link or unlink call.
type Call = Pin<Box<dyn Future<Output = Result<(), Error>> + Send>>;

/// Answers refreshes with a fresh session and every other request with
/// `status`, as Nakama does for a rejected credential.
fn fake_answering(status: u16) -> Arc<FakeHttpTransport> {
    FakeHttpTransport::new(move |request| {
        if path(request) == REFRESH_PATH {
            return json_response(200, refresh_response());
        }
        let body = json!({"code": 16, "message": "Could not authenticate profile."});
        json_response(status, body)
    })
}

/// Every link and unlink call that verifies a third-party credential, with
/// the path each one sends to.
fn credential_calls(c: &Client, s: &Session) -> Vec<(&'static str, Call)> {
    let facebook = FacebookImport::default();
    vec![
        (
            "/v2/account/link/apple",
            Box::pin(c.link_apple(s, "t", true)),
        ),
        ("/v2/account/unlink/apple", Box::pin(c.unlink_apple(s, "t"))),
        (
            "/v2/account/link/google",
            Box::pin(c.link_google(s, "t", true)),
        ),
        (
            "/v2/account/unlink/google",
            Box::pin(c.unlink_google(s, "t")),
        ),
        (
            "/v2/account/link/facebook",
            Box::pin(c.link_facebook(s, "t", facebook)),
        ),
        (
            "/v2/account/unlink/facebook",
            Box::pin(c.unlink_facebook(s, "t")),
        ),
        (
            "/v2/account/link/facebookinstantgame",
            Box::pin(c.link_facebook_instant_game(s, "t")),
        ),
        (
            "/v2/account/unlink/facebookinstantgame",
            Box::pin(c.unlink_facebook_instant_game(s, "t")),
        ),
        (
            "/v2/account/link/gamecenter",
            Box::pin(c.link_game_center(s, creds())),
        ),
        (
            "/v2/account/unlink/gamecenter",
            Box::pin(c.unlink_game_center(s, creds())),
        ),
        (
            "/v2/account/link/steam",
            Box::pin(c.link_steam(s, "t", false)),
        ),
        ("/v2/account/unlink/steam", Box::pin(c.unlink_steam(s, "t"))),
        ("/v2/account/link", Box::pin(c.link(s, "p", payload()))),
        ("/v2/account/unlink", Box::pin(c.unlink(s, "p", payload()))),
    ]
}

/// The link and unlink calls whose only credential is the session's own
/// identifier, with the path each one sends to.
fn identity_calls(c: &Client, s: &Session) -> Vec<(&'static str, Call)> {
    vec![
        (
            "/v2/account/link/device",
            Box::pin(c.link_device(s, "device-0001")),
        ),
        (
            "/v2/account/unlink/device",
            Box::pin(c.unlink_device(s, "device-0001")),
        ),
        (
            "/v2/account/link/custom",
            Box::pin(c.link_custom(s, "custom-0001")),
        ),
        (
            "/v2/account/unlink/custom",
            Box::pin(c.unlink_custom(s, "custom-0001")),
        ),
        (
            "/v2/account/link/email",
            Box::pin(c.link_email(s, "a@b.c", "password-1234")),
        ),
        (
            "/v2/account/unlink/email",
            Box::pin(c.unlink_email(s, "a@b.c", "password-1234")),
        ),
    ]
}

/// Nakama answers a rejected credential with 401, as it does a rejected
/// session. Resending would verify the credential twice and rotate the
/// session's tokens, so these calls return the 401 after one request
/// (`link_google` and `unlink_steam` among them).
#[tokio::test]
async fn credential_calls_return_401_without_refresh_or_resend() {
    let (fake, s) = (fake_answering(401), session());
    let client = client(&fake);
    let mut refreshed = client.session_refreshed();
    let token = s.token();
    let mut expected = Vec::new();

    for (route, call) in credential_calls(&client, &s) {
        let result = call.await;
        assert!(
            matches!(result, Err(Error::Api { status: 401, .. })),
            "{route}: got {result:?}"
        );
        expected.push(route);
    }

    assert_eq!(paths(&fake), expected);
    assert_eq!(s.token(), token);
    assert!(refreshed.try_recv().is_err(), "the session was refreshed");
}

#[tokio::test]
async fn identity_calls_refresh_and_resend_once_after_401() {
    let (fake, s) = (fake_answering(401), session());
    let client = client(&fake);
    let mut expected = Vec::new();

    for (route, call) in identity_calls(&client, &s) {
        let result = call.await;
        assert!(
            matches!(result, Err(Error::Api { status: 401, .. })),
            "{route}: got {result:?}"
        );
        expected.extend([route, REFRESH_PATH, route]);
    }

    assert_eq!(paths(&fake), expected);
}

#[tokio::test]
async fn credential_calls_still_refresh_an_expiring_token_first() {
    let fake = fake_answering(200);
    let s = session_expiring_in(5, 7200);
    let old = s.token();

    client(&fake)
        .link_google(&s, "fake-token", false)
        .await
        .unwrap();

    assert_eq!(paths(&fake), [REFRESH_PATH, "/v2/account/link/google"]);
    assert_ne!(s.token(), old);
    let auth = format!("Bearer {}", s.token());
    assert_eq!(
        header(&fake.requests()[1], "Authorization"),
        Some(auth.as_str())
    );
}
