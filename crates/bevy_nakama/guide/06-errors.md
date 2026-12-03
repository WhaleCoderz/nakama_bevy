Errors and retries: what each error means, what the client retries for you, and what to retry
yourself.

# One error type

Every fallible call returns [`Error`], in Bevy as the `result` of [`NakamaTaskDone`]. It is `Clone`
and `PartialEq`, so tests can compare it, and its `Display` is a message, usually one line; a
proxy's error body passes through verbatim. It is `#[non_exhaustive]`, so a `match` on it needs a
`_` arm.

| Variant | Meaning |
|---|---|
| `Api { status, code, message }` | the server answered with a status that is not 2xx: see below |
| `Transport(String)` | connect, DNS, TLS or IO failure |
| `Timeout` | no answer in time: see below |
| `InvalidToken(String)` | a JWT could not be parsed, as when [`Session::restore`] gets a malformed token |
| `SessionExpired` | the refresh token has expired: authenticate again |
| `Decode(String)` | the response body did not match the expected type |
| `InvalidArgument(String)` | an argument failed a client-side check, and no request was sent |
| `Internal(String)` | an unexpected internal failure, for example after the tokio runtime the client borrowed has shut down |
| `Realtime { code, message, context }` | the server answered a socket request with an error |
| `NotConnected` | the call needs a connected socket |
| `AlreadyConnected` | the socket is already connected or connecting |
| `Disconnected(DisconnectInfo)` | the socket disconnected before the call finished |

**`Api`** carries the HTTP `status`, a [`GrpcCode`] and the server's `message`. A body that is not
a Nakama error becomes `GrpcCode::Unknown`, with the body as the message. The client does not
follow redirects, so a 3xx is an `Api` error too, whose message says to check `host`, `port` and
`use_ssl`. A socket connect the server refuses is an `Api` error with the HTTP status and an empty
message, and a 401 there has `GrpcCode::Unauthenticated`. A wrong server key gets 401
`Unauthenticated` `Server key invalid`.

**`Timeout`** has three sources:

- an HTTP call with no response within [`ClientConfig::timeout`] (10 s by default);
- a socket request with no reply within [`SocketConfig::request_timeout`] (15 s by default);
- a socket connect that did not open within [`SocketConfig::connect_timeout`] (10 s by default).

**`Realtime`** has a [`RealtimeErrorCode`], such as `MatchNotFound` or `BadInput`, the server's
message, and a `context` map whose details differ for each error.

# What the client retries for you

Only one thing, and only with [`ClientConfig::auto_refresh`] on: a rejected session.

- A call that needs a session refreshes the session first when its token is about to expire. If
  the server answers 401 anyway, the client refreshes the session and sends the call once more.
- Connecting the socket does the same.
- The social link and unlink calls and the friend imports never resend after a 401. [`Client::rpc`]
  and the calls to a provider registered on the server resend only after Nakama's own
  `Auth token invalid`. The [sessions chapter](crate::guide::sessions) explains why.

The client does not retry anything else. A `Transport` error or a `Timeout` comes straight back
to you. An HTTP request is sent when its future is first polled, and then runs to completion even
if the future is dropped. A socket request is queued when its method is called.

# What to retry yourself

- **`Transport` and `Timeout`:** the connection failed, or no answer came in time. Retrying later
  is reasonable, after a wait, as the mobile example waits about 2 s between reconnects. A
  `Timeout` means that no answer arrived, not that the server did nothing, so before you retry a
  call that changes state, make sure that doing it twice is harmless.
- **`SessionExpired`:** no retry helps. Authenticate again.
- **`NotConnected` and `Disconnected`:** reconnect the socket, as in [the mobile
  chapter](crate::guide::mobile), then send again what the game still needs.
- **`AlreadyConnected`:** a connect is already in flight or done. It is not a failure: wait for that
  connect, or stop.
- **`Api`, `Realtime` and `InvalidArgument`:** the server answered the call with an error, or the
  client refused to send it. Decide from the `code` and the `message`. For example, a `NotFound`
  does not go away by sending the same call again.
- **`Decode`, `InvalidToken` and `Internal`:** log and report them. They come from the data or the
  client itself: a response the client cannot read, a malformed stored token, or a client whose
  runtime has shut down.

One way to sort the errors in a game:

```rust
use bevy_nakama::prelude::*;

/// What the game does after a failed call.
enum NextStep {
    RetryLater,
    SignInAgain,
    Reconnect,
    /// Nothing failed: another connect is in flight or done.
    Wait,
    Report,
}

fn next_step(error: &Error) -> NextStep {
    match error {
        // For a call that changes state, only if doing it twice is harmless.
        Error::Transport(_) | Error::Timeout => NextStep::RetryLater,
        Error::SessionExpired => NextStep::SignInAgain,
        Error::NotConnected | Error::Disconnected(_) => NextStep::Reconnect,
        Error::AlreadyConnected => NextStep::Wait,
        _ => NextStep::Report,
    }
}
```

# Errors in Bevy

- A request's error reaches only the observers of its task entity. A task with no observer drops
  its result, error included.
- [`SocketError`] carries an error the server pushed that belongs to no request.
- [`SocketDisconnected`] carries why the connection ended. Its codes are listed in [the realtime
  socket chapter](crate::guide::realtime_socket).

[`Error`]: nakama_client::Error
[`GrpcCode`]: nakama_client::GrpcCode
[`RealtimeErrorCode`]: nakama_client::RealtimeErrorCode
[`Session::restore`]: nakama_client::Session::restore
[`Client::rpc`]: nakama_client::Client::rpc
[`ClientConfig::timeout`]: nakama_client::ClientConfig::timeout
[`ClientConfig::auto_refresh`]: nakama_client::ClientConfig::auto_refresh
[`SocketConfig::request_timeout`]: nakama_client::SocketConfig::request_timeout
[`SocketConfig::connect_timeout`]: nakama_client::SocketConfig::connect_timeout
[`NakamaTaskDone`]: crate::NakamaTaskDone
[`SocketError`]: crate::SocketError
[`SocketDisconnected`]: crate::SocketDisconnected
