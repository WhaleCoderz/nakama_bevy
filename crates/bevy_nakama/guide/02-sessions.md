Authentication and sessions: what the client refreshes for you, how to keep the tokens, and how
to link more ways to sign in.

# The session handle

Every `authenticate_*` call returns a [`Session`]. It is a cheap handle: clone it freely, and every
clone sees the new tokens when the session is refreshed. [`Session::data`] returns an immutable
snapshot ([`SessionData`]) with the tokens, the user id, the username, the session variables and
the expiry times.

The `Debug` output of `Session` and `SessionData` prints both tokens as `<redacted>`. Never log the
tokens, and never put them in a URL of your own.

# Automatic refresh

With [`ClientConfig::auto_refresh`] on, which is the default, every call that needs a session
does two things for you:

1. Before it sends, it refreshes the session if the auth token expires within
   [`ClientConfig::auto_refresh_threshold`] (15 s by default).
2. If the server answers 401 anyway, as when the device clock is wrong, it refreshes the session
   and sends the call once more. A second 401 is returned to you. There is no second try when
   step 1 has just refreshed, or when the session has no refresh token.

Calls that run at the same time on the same session share one refresh, so a burst of calls does
not refresh the session once per call. Connecting the realtime socket follows the same rules (see
[the realtime socket chapter](crate::guide::realtime_socket)).

Three kinds of call handle a 401 differently:

- **Calls that verify a third-party credential** do not refresh and resend after a 401, because
  the server also answers a bad credential with 401. These are the social `link_*` and `unlink_*`
  calls (Apple, Google, Facebook, Facebook Instant Games, Game Center, Steam, and
  [`link`](nakama_client::Client::link) for a provider registered in the server runtime), and the
  Facebook and Steam friend imports. They still refresh a token about to expire first.
- **[`Client::rpc`], and the purchase and subscription calls that go to a provider registered on
  the server** ([`validate_purchase`](nakama_client::Client::validate_purchase) and
  [`validate_subscription`](nakama_client::Client::validate_subscription)), refresh and resend only
  when the 401 is Nakama's own `Auth token invalid`. The server code they run can answer 401
  itself, and resending would run it twice.
- **With `auto_refresh` off**, every call runs once with the current token.

When the refresh token has expired too, the session cannot be renewed, and the call fails with
[`Error::SessionExpired`]. Authenticate again.

To refresh on demand, for example to change the session variables, call
[`Client::session_refresh`]. Non-empty `vars` replace the session variables, and an empty map
keeps the current ones.

# Keep the new tokens

The plugin sends a [`SessionRefreshed`] message whenever the client refreshes a session,
automatically or on request. Store the new tokens there, so the next launch can restore the
session:

```rust
use bevy::prelude::*;
use bevy_nakama::prelude::*;

fn keep_refreshed_tokens(mut refreshed: MessageReader<SessionRefreshed>) {
    for SessionRefreshed { session } in refreshed.read() {
        let data = session.data();
        save_tokens(&data.token, &data.refresh_token);
    }
}

/// Your game's secure storage. Never log the tokens.
fn save_tokens(_token: &str, _refresh_token: &str) {}
```

Like every reader of network messages, this system must run every frame. The client's refresh
channel holds up to 16 unread refreshes. The plugin reads it every frame and logs a warning if it
ever falls behind.

# Restore a session

[`Session::restore`] builds a session from stored tokens. Pass an empty refresh token if there is
none. Its `created` flag is `false`.

```rust
use bevy_nakama::prelude::*;

/// The stored session, if it is still valid or its refresh token can renew it.
fn restore(token: &str, refresh_token: &str) -> Option<Session> {
    let session = Session::restore(token, refresh_token).ok()?;
    let can_renew = !session.refresh_token().is_empty() && !session.is_refresh_expired();
    (can_renew || !session.is_expired()).then_some(session)
}
```

When it returns `None`, authenticate again. An auth token that has expired is fine: the next call
refreshes it while the refresh token is valid. A session without a refresh token cannot be renewed,
so it is kept only until its auth token expires.

# Log out

[`Client::session_logout`] invalidates the session's auth and refresh tokens. Like every
authenticated call, it first refreshes a token that is about to expire, so a game that idled past
the token's lifetime can still log out. That refresh reaches `SessionRefreshed` right before the
tokens are revoked: do not store tokens from that message after you call `session_logout`.
[`Error::SessionExpired`] from `session_logout` means the session could not be renewed, so treat
it as already logged out.

# Link more ways to sign in

A player who started with a device id can link another device id, an email, a custom id or a
social account to the same account. Each `link_*` method has an `unlink_*` counterpart.

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::prelude::*;

/// Links the email and password the player typed in.
fn link_email(
    commands: &mut Commands,
    nakama: &Nakama,
    session: &Session,
    email: &str,
    password: &str,
) {
    commands
        .spawn_nakama_task(nakama.link_email(session, email, password))
        .observe(|done: On<NakamaTaskDone<()>>| match &done.result {
            Ok(()) => info!("email linked"),
            Err(e) => warn!("link failed: {e}"),
        });
}
```

`link_device`, `link_email` and `link_custom` refresh and resend after a 401 like other calls. The
social links do not, as described above: a 401 from them means the server rejected the session or
the credential.

Next: [The realtime socket](crate::guide::realtime_socket).

[`Session`]: nakama_client::Session
[`Session::data`]: nakama_client::Session::data
[`Session::restore`]: nakama_client::Session::restore
[`SessionData`]: nakama_client::SessionData
[`ClientConfig::auto_refresh`]: nakama_client::ClientConfig::auto_refresh
[`ClientConfig::auto_refresh_threshold`]: nakama_client::ClientConfig::auto_refresh_threshold
[`Client::session_refresh`]: nakama_client::Client::session_refresh
[`Client::rpc`]: nakama_client::Client::rpc
[`Client::session_logout`]: nakama_client::Client::session_logout
[`Error::SessionExpired`]: nakama_client::Error::SessionExpired
[`SessionRefreshed`]: crate::SessionRefreshed
