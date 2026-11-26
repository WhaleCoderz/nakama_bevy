//! Integration tests for `Session` parsing and redaction.

use nakama_client::testing::fake_jwt;
use nakama_client::{Error, Session};

#[test]
fn restore_parses_claims() {
    let token = fake_jwt("u1", "bob", 5000, &[("k", "v")]);
    let session = Session::restore(&token, "").unwrap();
    assert_eq!(session.user_id(), "u1");
    assert_eq!(session.username(), "bob");
    assert_eq!(session.vars()["k"], "v");
    assert!(!session.created());
    assert_eq!(session.data().expires_at, 5000);
    assert_eq!(session.token(), token);
}

#[test]
fn expiry_checks() {
    let session = Session::restore(&fake_jwt("u1", "bob", 1000, &[]), "").unwrap();
    assert!(!session.is_expired_at(999));
    assert!(session.is_expired_at(1000));
}

#[test]
fn refresh_expiry_none_when_empty() {
    let session = Session::restore(&fake_jwt("u1", "bob", 1000, &[]), "").unwrap();
    assert_eq!(session.data().refresh_expires_at, None);
    assert!(!session.is_refresh_expired());
    assert!(!session.is_refresh_expired_at(i64::MAX));
}

#[test]
fn refresh_token_exp_is_parsed() {
    let refresh = fake_jwt("u1", "bob", 2000, &[]);
    let session = Session::restore(&fake_jwt("u1", "bob", 1000, &[]), &refresh).unwrap();
    assert_eq!(session.data().refresh_expires_at, Some(2000));
    assert!(!session.is_refresh_expired_at(1999));
    assert!(session.is_refresh_expired_at(2000));
    assert!(session.is_refresh_expired());
}

#[test]
fn malformed_refresh_token_is_error() {
    let token = fake_jwt("u1", "bob", 1000, &[]);
    assert!(matches!(
        Session::restore(&token, "garbage"),
        Err(Error::InvalidToken(_))
    ));
}

#[test]
fn malformed_token_is_error() {
    assert!(matches!(
        Session::restore("not-a-jwt", ""),
        Err(Error::InvalidToken(_))
    ));
    // Valid base64url, but not JSON.
    assert!(matches!(
        Session::restore("aaa.bm90IGpzb24.ccc", ""),
        Err(Error::InvalidToken(_))
    ));
}

#[test]
fn missing_uid_or_exp_is_error() {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let jwt =
        |claims: serde_json::Value| format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()));
    let no_uid = jwt(serde_json::json!({ "usn": "bob", "exp": 10 }));
    let no_exp = jwt(serde_json::json!({ "uid": "u1", "usn": "bob" }));
    let no_usn = jwt(serde_json::json!({ "uid": "u1", "exp": 10 }));
    assert!(matches!(
        Session::restore(&no_uid, ""),
        Err(Error::InvalidToken(_))
    ));
    assert!(matches!(
        Session::restore(&no_exp, ""),
        Err(Error::InvalidToken(_))
    ));
    assert_eq!(Session::restore(&no_usn, "").unwrap().username(), "");
}

#[test]
fn padded_payload_is_accepted() {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE;
    let payload = URL_SAFE.encode(r#"{"uid":"u12","usn":"b","exp":10}"#);
    assert!(payload.ends_with('='));
    let session = Session::restore(&format!("h.{payload}.s"), "").unwrap();
    assert_eq!(session.user_id(), "u12");
}

#[test]
fn non_string_vars_are_skipped() {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let claims = serde_json::json!({
        "uid": "u1", "usn": "bob", "exp": 10, "vrs": { "a": "x", "b": 1 },
    });
    let token = format!("h.{}.s", URL_SAFE_NO_PAD.encode(claims.to_string()));
    let session = Session::restore(&token, "").unwrap();
    assert_eq!(session.vars().len(), 1);
    assert_eq!(session.vars()["a"], "x");
}

#[test]
fn debug_redacts_tokens() {
    let token = fake_jwt("u1", "bob", 1000, &[]);
    let refresh = fake_jwt("u1", "bob", 2000, &[]);
    let session = Session::restore(&token, &refresh).unwrap();
    let shown = format!("{session:?} {:?}", session.data());
    assert!(!shown.contains(&token));
    assert!(!shown.contains(&refresh));
    assert!(shown.contains("<redacted>"));
}

#[test]
fn session_is_send_sync() {
    fn assert_send_sync<T: Send + Sync + Clone + 'static>() {}
    assert_send_sync::<Session>();
}
