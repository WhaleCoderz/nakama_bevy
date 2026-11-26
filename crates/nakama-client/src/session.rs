//! Authenticated session: JWT claims parsing and a shared, swappable handle.

use crate::{Error, api};
use base64::Engine;
use base64::engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD};
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// An immutable snapshot of a session's tokens and claims.
#[derive(Clone, PartialEq)]
pub struct SessionData {
    /// The auth token (JWT).
    pub token: String,
    /// The refresh token (JWT), empty when the server issued none.
    pub refresh_token: String,
    /// Whether the account was created by the authenticate call.
    pub created: bool,
    /// The user id (`uid` claim).
    pub user_id: String,
    /// The username (`usn` claim), empty when absent.
    pub username: String,
    /// Custom session variables (`vrs` claim); non-string values are skipped.
    pub vars: HashMap<String, String>,
    /// Auth token expiry, unix seconds (`exp` claim).
    pub expires_at: i64,
    /// Refresh token expiry in unix seconds, `None` when there is no refresh token.
    pub refresh_expires_at: Option<i64>,
}

impl fmt::Debug for SessionData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionData")
            .field("token", &"<redacted>")
            .field("refresh_token", &"<redacted>")
            .field("created", &self.created)
            .field("user_id", &self.user_id)
            .field("username", &self.username)
            .field("expires_at", &self.expires_at)
            .field("refresh_expires_at", &self.refresh_expires_at)
            .finish_non_exhaustive()
    }
}

struct Inner {
    data: RwLock<Arc<SessionData>>,
    #[allow(dead_code)] // read via `refresh_lock()` once the client pipeline lands
    refresh_lock: tokio::sync::Mutex<()>,
}

/// A cheaply clonable handle to a session. All clones observe token refreshes.
#[derive(Clone)]
pub struct Session {
    inner: Arc<Inner>,
}

const _: fn() = || {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<Session>();
};

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Session").field(&*self.data()).finish()
    }
}

impl Session {
    /// Restores a session from stored tokens. `created` is `false`.
    ///
    /// Pass an empty `refresh_token` if there is none. A non-empty but
    /// malformed refresh token is an error.
    pub fn restore(token: &str, refresh_token: &str) -> Result<Session, Error> {
        Self::from_tokens(token, refresh_token, false)
    }

    // Used by the client pipeline in later tasks; remove the allow once wired.
    #[allow(dead_code)]
    pub(crate) fn from_api(s: api::Session) -> Result<Session, Error> {
        Self::from_tokens(&s.token, &s.refresh_token, s.created)
    }

    fn from_tokens(token: &str, refresh_token: &str, created: bool) -> Result<Session, Error> {
        let claims = parse_claims(token)?;
        let refresh_expires_at = if refresh_token.is_empty() {
            None
        } else {
            Some(parse_claims_exp(refresh_token)?)
        };
        let data = SessionData {
            token: token.to_owned(),
            refresh_token: refresh_token.to_owned(),
            created,
            user_id: claims.user_id,
            username: claims.username,
            vars: claims.vars,
            expires_at: claims.expires_at,
            refresh_expires_at,
        };
        Ok(Session {
            inner: Arc::new(Inner {
                data: RwLock::new(Arc::new(data)),
                refresh_lock: tokio::sync::Mutex::new(()),
            }),
        })
    }

    /// The current immutable snapshot.
    pub fn data(&self) -> Arc<SessionData> {
        // The snapshot is never mutated in place, so a poisoned lock is still consistent.
        let guard = self.inner.data.read().unwrap_or_else(|e| e.into_inner());
        Arc::clone(&guard)
    }

    /// The current auth token.
    pub fn token(&self) -> String {
        self.data().token.clone()
    }

    /// The current refresh token (empty when none).
    pub fn refresh_token(&self) -> String {
        self.data().refresh_token.clone()
    }

    /// The user id.
    pub fn user_id(&self) -> String {
        self.data().user_id.clone()
    }

    /// The username.
    pub fn username(&self) -> String {
        self.data().username.clone()
    }

    /// Whether the account was created by the authenticate call.
    pub fn created(&self) -> bool {
        self.data().created
    }

    /// The custom session variables.
    pub fn vars(&self) -> HashMap<String, String> {
        self.data().vars.clone()
    }

    /// Whether the auth token has expired according to the system clock.
    pub fn is_expired(&self) -> bool {
        self.is_expired_at(now_unix())
    }

    /// Whether the auth token is expired at `unix_secs`.
    pub fn is_expired_at(&self, unix_secs: i64) -> bool {
        self.data().expires_at <= unix_secs
    }

    /// Whether the refresh token has expired according to the system clock.
    /// Always `false` when there is no refresh token.
    pub fn is_refresh_expired(&self) -> bool {
        self.is_refresh_expired_at(now_unix())
    }

    /// Whether the refresh token is expired at `unix_secs`.
    pub fn is_refresh_expired_at(&self, unix_secs: i64) -> bool {
        self.data()
            .refresh_expires_at
            .is_some_and(|exp| exp <= unix_secs)
    }

    // Used by the client pipeline in later tasks; remove the allow once wired.
    #[allow(dead_code)]
    pub(crate) fn expires_within(&self, window: Duration, now_unix: i64) -> bool {
        let window = i64::try_from(window.as_secs()).unwrap_or(i64::MAX);
        self.data().expires_at <= now_unix.saturating_add(window)
    }

    /// Swaps in a new snapshot, visible to every clone of this handle.
    // Used by the client pipeline in later tasks; remove the allow once wired.
    #[allow(dead_code)]
    pub(crate) fn replace(&self, data: SessionData) {
        let mut guard = self.inner.data.write().unwrap_or_else(|e| e.into_inner());
        *guard = Arc::new(data);
    }

    // Used by the client pipeline in later tasks; remove the allow once wired.
    #[allow(dead_code)]
    pub(crate) fn refresh_lock(&self) -> &tokio::sync::Mutex<()> {
        &self.inner.refresh_lock
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

struct Claims {
    user_id: String,
    username: String,
    vars: HashMap<String, String>,
    expires_at: i64,
}

fn invalid(reason: &str) -> Error {
    Error::InvalidToken(reason.to_owned())
}

fn payload_json(token: &str) -> Result<serde_json::Value, Error> {
    let payload = token
        .split('.')
        .nth(1)
        .filter(|_| token.split('.').count() == 3)
        .ok_or_else(|| invalid("expected three dot-separated segments"))?;
    let payload = payload.trim_end_matches('=');
    let bytes = URL_SAFE_NO_PAD
        .decode(payload)
        .or_else(|_| URL_SAFE.decode(payload))
        .map_err(|_| invalid("payload is not valid base64url"))?;
    serde_json::from_slice(&bytes).map_err(|_| invalid("payload is not valid JSON"))
}

fn exp_claim(json: &serde_json::Value) -> Result<i64, Error> {
    json.get("exp")
        .and_then(serde_json::Value::as_i64)
        .ok_or_else(|| invalid("missing `exp` claim"))
}

fn parse_claims_exp(token: &str) -> Result<i64, Error> {
    exp_claim(&payload_json(token)?)
}

fn parse_claims(token: &str) -> Result<Claims, Error> {
    let json = payload_json(token)?;
    let user_id = json
        .get("uid")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| invalid("missing `uid` claim"))?
        .to_owned();
    let username = json
        .get("usn")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned();
    Ok(Claims {
        user_id,
        username,
        vars: string_vars(json.get("vrs")),
        expires_at: exp_claim(&json)?,
    })
}

fn string_vars(vrs: Option<&serde_json::Value>) -> HashMap<String, String> {
    let Some(map) = vrs.and_then(serde_json::Value::as_object) else {
        return HashMap::new();
    };
    let mut vars = HashMap::new();
    for (key, value) in map {
        match value.as_str() {
            Some(text) => {
                vars.insert(key.clone(), text.to_owned());
            }
            None => tracing::warn!(key = %key, "skipping non-string session variable"),
        }
    }
    vars
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::fake_jwt;

    #[test]
    fn replace_is_visible_to_clones() {
        let original = Session::restore(&fake_jwt("u1", "bob", 1000, &[]), "").unwrap();
        let clone = original.clone();
        let old_snapshot = original.data();

        let next = SessionData {
            user_id: "u2".into(),
            ..(*old_snapshot).clone()
        };
        original.replace(next);

        assert_eq!(clone.user_id(), "u2");
        assert_eq!(old_snapshot.user_id, "u1");
    }

    #[test]
    fn from_api_sets_created_and_tokens() {
        let api_session = api::Session {
            created: true,
            token: fake_jwt("u1", "bob", 1000, &[]),
            refresh_token: fake_jwt("u1", "bob", 2000, &[]),
        };
        let session = Session::from_api(api_session).unwrap();
        assert!(session.created());
        assert_eq!(session.data().refresh_expires_at, Some(2000));
        assert_eq!(session.refresh_token(), session.data().refresh_token);
    }

    #[test]
    fn refresh_lock_is_shared_between_clones() {
        let session = Session::restore(&fake_jwt("u1", "bob", 1000, &[]), "").unwrap();
        let clone = session.clone();
        let _guard = session.refresh_lock().try_lock().unwrap();
        assert!(clone.refresh_lock().try_lock().is_err());
    }

    #[test]
    fn expires_within_window() {
        let soon = Session::restore(&fake_jwt("u1", "bob", 110, &[]), "").unwrap();
        assert!(soon.expires_within(Duration::from_secs(15), 100));
        let later = Session::restore(&fake_jwt("u1", "bob", 3700, &[]), "").unwrap();
        assert!(!later.expires_within(Duration::from_secs(15), 100));
    }

    #[test]
    fn is_expired_uses_system_clock() {
        let past = Session::restore(&fake_jwt("u1", "bob", 1, &[]), "").unwrap();
        let future = Session::restore(&fake_jwt("u1", "bob", i64::MAX, &[]), "").unwrap();
        assert!(past.is_expired());
        assert!(!future.is_expired());
    }
}
