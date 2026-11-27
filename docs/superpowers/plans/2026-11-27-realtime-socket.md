# Phase 3a: Realtime Socket Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship Nakama's realtime socket in `nakama-client` (connect, heartbeat, disconnect, realtime RPC, status, matches, matchmaker, notifications) and surface it in Bevy through `bevy_nakama`, with a two-player example.

**Architecture:** A `Socket` handle owns no I/O itself. Its connection is run by a background driver task on the client's runtime:
- the driver matches each response to its request by `cid`;
- it publishes server pushes on one `tokio::sync::broadcast` channel of `RealtimeEvent`;
- it runs the heartbeat.

The WebSocket sits behind a public `SocketTransport` trait, as `HttpTransport` does for HTTP. Its real implementation uses `tokio-websockets`, and tests use an in-memory fake. On the Bevy side:
- `NakamaSocket` is a resource;
- requests go through `spawn_nakama_task`;
- one forwarder turns each event into its own Bevy message.

**Tech Stack:**
- Rust 2024 and tokio;
- `tokio-websockets` 0.13 on rustls 0.23 with `ring`;
- prost and pbjson, both generated in `src/realtime.rs`;
- Bevy 0.20.

**Spec:** `docs/superpowers/specs/2026-11-27-realtime-socket-design.md` (parent: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`)

## Global Constraints

- `nakama-client` must not depend on Bevy. `bevy_nakama` has no per-endpoint code; the event forwarder maps one line per event, as the spec requires.
- `edition = "2024"`, `rust-version = "1.97.1"`, Bevy `0.20` with `default-features = false`, Nakama server `3.42.0`.
- TLS is rustls `0.23` with `ring` and `webpki-roots`. `aws-lc-rs` and `aws-lc-sys` are banned, and `cargo deny check` stays green.
- The WebSocket library is `tokio-websockets` 0.13. Use `default-features = false` with features `client`, `ring`, `rustls-bring-your-own-connector` and one RNG backend. The dependency tree must contain no `aws-lc-rs` and no `tungstenite`.
- Tokens never appear in `Debug` output, logs or error text, including logs from dependencies at any level and the socket URL (`?token=`).
- Every request method takes every field of its 3.42 proto message.
- Socket futures are `-> impl Future<Output = Result<T, Error>> + Send + use<>`.
- Files stay at 200-400 lines (800 max) and functions under 50 lines. No `unsafe`. The test comes first. Coverage stays at least 80% of lines, excluding `src/generated/` and `xtask/`.
- Never edit `crates/nakama-client/src/generated/`.
- The socket URL is `ws(s)://host:port/ws?token=<url-encoded>&status=<bool>&format=protobuf`, and `format` is omitted for JSON. It uses `wss` when `ClientConfig::use_ssl` is true.
- Defaults:
  - `Protocol::Protobuf`;
  - `heartbeat_interval: Some(5 s)`;
  - `tls: None`, which means the `src/tls.rs` config.
- Disconnect codes:
  - `1000` for a normal closure;
  - `4000` for a heartbeat failure;
  - `4001` for a transport error.
- Protobuf travels in binary frames and JSON in text frames, with proto field names (pbjson `preserve_proto_field_names`). Decoding ignores unknown fields and enum values.
- Unknown or malformed frames are logged at `warn`, without the payload, and skipped. The socket stays up.
- Every command in `AGENTS.md` → Commands passes at the end of each task. `cargo xtask itest` is the exception: it needs Docker and becomes required at Task 7.

## Review Focus

1. **A request sent before `connect` finishes**, or before it was ever called, fails at once with `Error::NotConnected`. It never hangs (Task 3).
2. **`disconnect()` while requests are in flight:**
   - every pending request fails with `Error::Disconnected`;
   - `RealtimeEvent::Disconnected` is emitted exactly once;
   - nothing panics (Task 3).
3. **Dropping the last `Socket` clone while connected** ends the driver and closes the connection with 1000, so no task is leaked (Task 3).
4. **A response that arrives for a request that already timed out** is ignored, without a panic or a misrouted result (Task 3).
5. **A Bevy app built from `MinimalPlugins`,** which has no `WindowPlugin` and so never registers `AppLifecycle`, adds `NakamaPlugin` without a panic (Task 8).

---

## File structure

| File | Responsibility |
|---|---|
| `crates/nakama-client/src/socket/mod.rs` | `Socket` public handle: connect, reconnect, disconnect, `is_connected`, `events`, `ping`; shared state |
| `crates/nakama-client/src/socket/config.rs` | `SocketConfig`, `Protocol`, default constants |
| `crates/nakama-client/src/socket/event.rs` | `RealtimeEvent`, `DisconnectInfo`, `close_code` constants |
| `crates/nakama-client/src/socket/codec.rs` | `Envelope` ⇄ `Frame` for both protocols |
| `crates/nakama-client/src/socket/url.rs` | socket URL builder |
| `crates/nakama-client/src/socket/driver.rs` | background loop: read, write, dispatch by `cid`, events, heartbeat |
| `crates/nakama-client/src/socket/matches.rs` | match and matchmaker request methods |
| `crates/nakama-client/src/socket/social.rs` | `rpc`, status follow, unfollow and update |
| `crates/nakama-client/src/transport/socket.rs` | `SocketTransport` trait, `Frame`, `ConnectRequest` |
| `crates/nakama-client/src/transport/websockets.rs` | `WebSocketsTransport` (`tokio-websockets`) |
| `crates/nakama-client/src/testing.rs` | adds `FakeSocketTransport` (behind `test-util`) |
| `crates/nakama-client/tests/realtime_*.rs` | live `#[ignore]` tests |
| `crates/bevy_nakama/src/socket.rs` | `NakamaSocket` resource, event forwarder, lifecycle ping |
| `crates/bevy_nakama/src/realtime_messages.rs` | the Bevy message types |
| `crates/bevy_nakama/examples/realtime_match.rs` | two-player example |

---

### Task 1: Socket config, events, errors and codec

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/socket/mod.rs` (module declarations only in this task), `socket/config.rs`, `socket/event.rs`, `socket/codec.rs`
- Create: `crates/nakama-client/src/transport/socket.rs` (only the `Frame` type in this task)
- Modify: `crates/nakama-client/src/error.rs`, `crates/nakama-client/src/lib.rs`, `crates/nakama-client/src/transport/mod.rs`

**Interfaces:**
- Produces:
  - `pub enum Protocol { Protobuf, Json }`, with `Default` returning `Protobuf`.
  - `pub struct SocketConfig { pub protocol: Protocol, pub heartbeat_interval: Option<Duration>, pub request_timeout: Duration, pub connect_timeout: Duration, pub event_capacity: usize, pub tls: Option<Arc<rustls::ClientConfig>> }`, with `Default` and a hand-written `Debug` that prints `tls` as `Some(..)` or `None`.
  - The constants `DEFAULT_HEARTBEAT_INTERVAL = 5 s`, `DEFAULT_REQUEST_TIMEOUT`, `DEFAULT_CONNECT_TIMEOUT` and `DEFAULT_EVENT_CAPACITY`. The last three values are the implementer's call; record them in the rustdoc.
  - `pub struct DisconnectInfo { pub code: u16, pub reason: String, pub remote: bool }`, deriving `Debug, Clone, PartialEq, Eq`.
  - `pub mod close_code { pub const NORMAL_CLOSURE: u16 = 1000; pub const HEARTBEAT_FAILURE: u16 = 4000; pub const TRANSPORT_ERROR: u16 = 4001; }`
  - `#[non_exhaustive] #[derive(Debug, Clone)] pub enum RealtimeEvent` with these variants:
    - `Connected`
    - `Disconnected(DisconnectInfo)`
    - `Error(realtime::Error)`
    - `MatchData(realtime::MatchData)`
    - `MatchPresence(realtime::MatchPresenceEvent)`
    - `MatchmakerMatched(realtime::MatchmakerMatched)`
    - `Notifications(realtime::Notifications)`
    - `StatusPresence(realtime::StatusPresenceEvent)`
  - `pub(crate) fn RealtimeEvent::from_push(message: envelope::Message) -> Option<RealtimeEvent>`. It maps the six server-push variants and returns `None` for everything else.
  - `pub enum Frame { Text(String), Binary(Vec<u8>), Close { code: u16, reason: String } }` in `transport/socket.rs`, deriving `Debug, Clone, PartialEq, Eq`. `Debug` is safe: frames never hold the URL.
  - `pub(crate) fn codec::encode(protocol: Protocol, envelope: &Envelope) -> Result<Frame, Error>` and `pub(crate) fn codec::decode(protocol: Protocol, frame: &Frame) -> Result<Envelope, Error>`. A `Close` frame, or a frame of the wrong kind, returns `Error::Decode`.
  - New `Error` variants:
    - `Realtime { code: RealtimeErrorCode, message: String, context: HashMap<String, String> }`
    - `NotConnected`
    - `AlreadyConnected`
    - `Disconnected(DisconnectInfo)`
  - `#[non_exhaustive] pub enum RealtimeErrorCode`, with the variants `RuntimeException=0`, `UnrecognizedPayload=1`, `MissingPayload=2`, `BadInput=3`, `MatchNotFound=4`, `MatchJoinRejected=5`, `RuntimeFunctionNotFound=6`, `RuntimeFunctionException=7` and `Unknown(i32)`, plus `pub fn from_i32(i32) -> Self`.
  - `impl From<realtime::Error> for Error`, which produces `Error::Realtime`.
  - Re-exports at the crate root: `Socket` (in Task 3), `SocketConfig`, `Protocol`, `RealtimeEvent`, `DisconnectInfo`, `RealtimeErrorCode`.

- [ ] **Step 1: Write the failing tests** in `socket/codec.rs` and `socket/event.rs`.

```rust
#[test]
fn json_uses_proto_field_names_and_text_frames() {
    let env = Envelope { cid: "1".into(), message: Some(envelope::Message::MatchDataSend(MatchDataSend {
        match_id: "m".into(), op_code: 1, data: vec![1, 2], presences: vec![], reliable: true })) };
    let Frame::Text(json) = encode(Protocol::Json, &env).unwrap() else { panic!("text frame expected") };
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["cid"], "1");
    assert_eq!(v["match_data_send"]["match_id"], "m");
    assert_eq!(v["match_data_send"]["data"], "AQI=");
}
#[test]
fn protobuf_uses_binary_frames_and_round_trips() { /* encode → Frame::Binary → decode == env */ }
#[test]
fn every_in_scope_message_round_trips_in_both_protocols() {
    // The envelope messages: Ping, Pong, Error, Rpc, Status, StatusFollow, StatusUnfollow,
    // StatusUpdate, StatusPresenceEvent, Match, MatchCreate, MatchJoin (both oneof arms),
    // MatchLeave, MatchData, MatchDataSend, MatchPresenceEvent, MatchmakerAdd,
    // MatchmakerTicket, MatchmakerRemove, MatchmakerMatched, Notifications.
    // Fill each with non-default values, then for each protocol assert decode(encode(e)) == e.
}
#[test]
fn decode_ignores_unknown_json_fields() { /* {"cid":"1","pong":{},"future_field":3} decodes to Pong */ }
#[test]
fn decode_rejects_close_and_wrong_frame_kind() { /* Close → Error::Decode; Text under Protobuf → Error::Decode */ }
#[test]
fn from_push_maps_server_pushes_only() {
    // One assert per push: Error, MatchData, MatchPresenceEvent, MatchmakerMatched,
    // Notifications, StatusPresenceEvent each map to their RealtimeEvent variant.
    assert!(matches!(RealtimeEvent::from_push(envelope::Message::MatchData(Default::default())), Some(RealtimeEvent::MatchData(_))));
    assert!(RealtimeEvent::from_push(envelope::Message::Pong(Default::default())).is_none());
    assert!(RealtimeEvent::from_push(envelope::Message::ChannelMessage(Default::default())).is_none());
}
#[test]
fn realtime_error_maps_code_message_and_context() {
    let e: Error = realtime::Error { code: 4, message: "gone".into(), context: [("k".into(), "v".into())].into() }.into();
    assert_eq!(e, Error::Realtime { code: RealtimeErrorCode::MatchNotFound, message: "gone".into(), context: [("k".into(), "v".into())].into() });
    assert_eq!(RealtimeErrorCode::from_i32(99), RealtimeErrorCode::Unknown(99));
}
#[test]
fn socket_config_defaults() {
    let c = SocketConfig::default();
    assert_eq!(c.protocol, Protocol::Protobuf);
    assert_eq!(c.heartbeat_interval, Some(Duration::from_secs(5)));
    assert!(c.tls.is_none());
}
```

- [ ] **Step 2: Run them and see them fail.** Run `cargo test -p nakama-client socket::`. They should fail to compile, because the module does not exist yet.
- [ ] **Step 3: Implement the types and the codec.** Protobuf uses `prost::Message::encode_to_vec` and `decode`. JSON uses `serde_json` with the generated pbjson impls.
- [ ] **Step 4: Run the checks and see them pass.** Run `cargo test -p nakama-client` and `cargo clippy --workspace --all-targets -- -D warnings`. Both should be green.
- [ ] **Step 5: Commit.** Message: `feat: add realtime socket config, events, errors and codec`

---

### Task 2: Socket transport seam, WebSocket transport and fake

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/transport/socket.rs`, `crates/nakama-client/src/transport/mod.rs`, `crates/nakama-client/Cargo.toml`, `crates/nakama-client/src/testing.rs`
- Create: `crates/nakama-client/src/transport/websockets.rs`, `crates/nakama-client/src/socket/url.rs`

**Interfaces:**
- Consumes: `Frame`, `Protocol`, `SocketConfig` (Task 1), `tls::client_config()`.
- Produces:
  - `pub type FrameSink = Pin<Box<dyn Sink<Frame, Error = Error> + Send>>`.
  - `pub type FrameStream = Pin<Box<dyn Stream<Item = Result<Frame, Error>> + Send>>`.
  - `pub struct ConnectRequest { pub url: String, pub tls: Option<Arc<rustls::ClientConfig>>, pub timeout: Duration }`. Its hand-written `Debug` prints the URL with everything after `?` replaced by `?<redacted>`.
  - `pub trait SocketTransport: Send + Sync { fn connect(&self, request: ConnectRequest) -> Pin<Box<dyn Future<Output = Result<(FrameSink, FrameStream), Error>> + Send>>; }`
  - `pub struct WebSocketsTransport` (`Default`), which implements `SocketTransport`. A `None` TLS config falls back to `tls::client_config()`.
  - `pub(crate) fn socket_url(config: &ClientConfig, token: &str, create_status: bool, protocol: Protocol) -> String`.
  - `FakeSocketTransport` in `testing.rs` (`cfg(any(test, feature = "test-util"))`):
    - `pub fn new(protocol: Protocol) -> Arc<Self>`
    - `pub fn on_send(&self, responder: impl Fn(&Envelope) -> Vec<Envelope> + Send + Sync + 'static)`. The replies are pushed to the client.
    - `pub fn sent(&self) -> Vec<Envelope>`
    - `pub fn sent_frames(&self) -> Vec<Frame>`
    - `pub fn push(&self, envelope: Envelope)`
    - `pub fn push_frame(&self, frame: Frame)`
    - `pub fn close_from_server(&self, code: u16, reason: &str)`
    - `pub fn break_connection(&self)`. The stream then yields `Err(Error::Transport(..))`.
    - `pub fn fail_next_connect(&self, error: Error)`
    - `pub fn delay_next_connect(&self, delay: Duration)`. It uses tokio time, so paused-time tests control it.
    - `pub fn connects(&self) -> Vec<ConnectRequest>`
- Dependencies:
  - `tokio-websockets = { version = "0.13", default-features = false, features = ["client", "ring", "rustls-bring-your-own-connector", <one RNG backend>] }`
  - `tokio-rustls = { version = "0.26", default-features = false }`, if `Connector` needs it
  - `futures-util = { version = "0.3", default-features = false, features = ["sink", "std"] }`
  - `futures-core` and `futures-sink`, as needed
  - the tokio features `time`, `macros` and `net`

- [ ] **Step 1: Write the failing tests.**

```rust
// socket/url.rs
#[test]
fn url_for_protobuf_over_tls() {
    let cfg = ClientConfig { host: "example.com".into(), port: 443, use_ssl: true, ..Default::default() };
    assert_eq!(socket_url(&cfg, "h.p.s", true, Protocol::Protobuf), "wss://example.com:443/ws?token=h.p.s&status=true&format=protobuf");
}
#[test]
fn url_for_json_omits_format() {
    let cfg = ClientConfig::default();
    assert_eq!(socket_url(&cfg, "h.p.s", false, Protocol::Json), "ws://127.0.0.1:7350/ws?token=h.p.s&status=false");
}
// transport/socket.rs
#[test]
fn connect_request_debug_redacts_query() {
    let r = ConnectRequest { url: "ws://h:1/ws?token=SECRET&status=true".into(), tls: None, timeout: Duration::from_secs(1) };
    let s = format!("{r:?}");
    assert!(!s.contains("SECRET") && s.contains("ws://h:1/ws?<redacted>"));
}
// transport/websockets.rs
#[test]
fn upgrade_rejection_maps_status() {
    // A helper that maps tokio_websockets::Error::Upgrade(DidNotSwitchProtocols(s)):
    // 401 → Error::Api { status: 401, code: GrpcCode::Unauthenticated, message: String::new() }
    // 500 → Error::Api { status: 500, code: GrpcCode::Unknown, message: String::new() }
}
#[tokio::test]
async fn websockets_transport_round_trips_against_a_local_server() {
    // A plain-ws server on 127.0.0.1:0 in the test, built with tokio-websockets `server`
    // as a dev-dependency feature. It echoes one binary frame, then closes with 1000.
    // Assert the echo, then Frame::Close { code: 1000, .. }.
}
// testing.rs
#[tokio::test]
async fn fake_socket_replies_through_responder_and_records_sent() { /* on_send replies to Ping with Pong of the same cid; sent() has the Ping */ }
```

- [ ] **Step 2: Run them and see them fail.** Run `cargo test -p nakama-client transport:: socket::url testing::`. They should fail to compile.
- [ ] **Step 3: Implement.**
  - `WebSocketsTransport` uses `tokio_websockets::ClientBuilder` with `Connector::Rustls`, built from the request's TLS config or the default.
  - It maps `tokio_websockets::Message` to `Frame`: text, binary and close. Ping and pong control frames are internal to the library.
  - It wraps the connect in `tokio::time::timeout(request.timeout)`, which gives `Error::Timeout`.
  - Every error string comes from `tokio_websockets::Error`'s `Display`, which never includes the URI.
- [ ] **Step 4: Run the checks and see them pass.**
  - `cargo test -p nakama-client` is green.
  - `cargo tree -p nakama-client -i aws-lc-rs` reports no match.
  - `cargo tree -p nakama-client -i tungstenite` reports no match.
  - `cargo deny check` is green.
- [ ] **Step 5: Commit.** Message: `feat: add the WebSocket transport for the realtime socket`

---

### Task 3: Socket core and driver

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/socket/mod.rs`, `crates/nakama-client/src/client/mod.rs`, `crates/nakama-client/src/client/refresh.rs`, `crates/nakama-client/src/lib.rs`
- Create: `crates/nakama-client/src/socket/driver.rs`

**Interfaces:**
- Consumes: everything from Tasks 1 and 2.
- Produces:
  - `Client::create_socket(&self, config: SocketConfig) -> Socket`, which uses `WebSocketsTransport`.
  - `Client::create_socket_with_transport(&self, config: SocketConfig, transport: Arc<dyn SocketTransport>) -> Socket`.
  - `#[derive(Clone)] pub struct Socket`. Its `Debug` shows no token.
  - `Socket::connect(&self, session: &Session, create_status: bool) -> impl Future<Output = Result<(), Error>> + Send + use<>`:
    - it first refreshes an expiring session when `auto_refresh` is on;
    - it returns `Error::AlreadyConnected` when the socket is connected or connecting;
    - a failure to build the default TLS config (`tls::client_config()`) is returned from here;
    - on success it emits `RealtimeEvent::Connected`.
  - `Socket::reconnect(&self) -> …Result<(), Error>`, which uses the last session and `create_status`, and refreshes that session first, as `connect` does. It returns `Error::NotConnected` if `connect` never ran.
  - `Socket::disconnect(&self) -> …Result<(), Error>`. It closes with 1000 and emits `Disconnected { code: 1000, remote: false }`.
  - `Socket::is_connected(&self) -> bool`
  - `Socket::events(&self) -> broadcast::Receiver<RealtimeEvent>`
  - `Socket::ping(&self) -> …Result<(), Error>`, which resolves when the matching `pong` arrives.
  - `pub(crate) fn Socket::request(&self, message: envelope::Message) -> impl Future<Output = Result<Envelope, Error>> + Send + use<>`. It sends with a fresh `cid` and resolves with the reply envelope. A reply carrying `Error` becomes `Error::Realtime`.
  - `pub(crate) fn Socket::send_unacked(&self, message: envelope::Message) -> …Result<(), Error>`. It sends with no `cid` and resolves once the driver has written the frame.
  - `pub(crate) async fn refresh::ensure_session_fresh(inner: &Inner, session: &Session) -> Result<(), Error>`. It is a no-op when `auto_refresh` is off, and otherwise runs `ensure_fresh`.
  - `pub(crate) async fn driver::drive(conn: (FrameSink, FrameStream), commands: mpsc::Receiver<Command>, ctx: DriverContext)`, which tests can call directly. `Command` and `DriverContext` are internal; their shape is the implementer's call.
  - `cid` values are decimal counters, starting at `"1"` per socket.
- Driver rules:
  - It dispatches by `cid` first: an envelope with a known `cid` resolves its request, whatever its message (an empty message is an acknowledgement). An unknown `cid` is ignored.
  - An envelope with no `cid` goes through `RealtimeEvent::from_push`. If that gives `None`, the driver logs at `warn` and skips it.
  - A decode error is logged at `warn` with the frame kind and length only, then skipped.
  - A request with no reply within `request_timeout` resolves to `Error::Timeout`, and its pending entry is removed.
  - When the connection ends, every pending request fails with `Error::Disconnected(info)`, and `RealtimeEvent::Disconnected(info)` is emitted exactly once. The cases:

    | How the connection ends | `info` |
    |---|---|
    | the server sends a `Close` frame | `{ code, reason, remote: true }` |
    | the stream errors or ends | `{ code: 4001, reason: <error text>, remote: false }` |
    | `disconnect()` or the last `Socket` clone is dropped | `{ code: 1000, remote: false }` |

  - The driver runs on the client's runtime, through the same spawn path as `Client::run`.

- [ ] **Step 1: Write the failing tests.** Use the fake and a `Client` built with a fake HTTP transport from `client::fixtures`.

```rust
#[tokio::test] async fn connect_sends_token_status_and_format_in_url()      // fake.connects()[0].url == socket_url(.., "<token>", true, Protobuf); events() yields Connected
#[tokio::test] async fn connect_refreshes_an_expiring_session_first()       // session_expiring_in(5, FAR_FUTURE): the fake HTTP saw REFRESH_PATH before the connect; the URL carries the new token
#[tokio::test] async fn connect_twice_is_already_connected()
#[tokio::test] async fn request_before_connect_is_not_connected()           // socket.ping() → Error::NotConnected (Review Focus 1)
#[tokio::test(start_paused = true)] async fn request_while_connecting_is_not_connected()  // delay_next_connect(1 s); spawn connect; ping() → Error::NotConnected at once; connect() again → Error::AlreadyConnected (Review Focus 1)
#[tokio::test] async fn reply_resolves_the_request_with_its_cid()           // responder answers Ping with Pong of the same cid → ping() Ok
#[tokio::test] async fn realtime_error_reply_becomes_error_realtime()
#[tokio::test] async fn unknown_cid_is_ignored()                            // push Pong with cid "999" → no panic, the next ping still works
#[tokio::test] async fn push_without_cid_is_broadcast()                     // push MatchData → events() yields RealtimeEvent::MatchData
#[tokio::test] async fn unknown_push_and_malformed_frame_keep_socket_up()   // push ChannelMessage, push_frame(Text("junk")) → ping() still Ok
#[tokio::test] async fn request_times_out_and_late_reply_is_ignored()       // request_timeout 50 ms, no responder → Error::Timeout; a later push of that cid changes nothing (Review Focus 4)
#[tokio::test] async fn server_close_fails_pending_and_emits_disconnected_once()
#[tokio::test] async fn broken_connection_reports_transport_error_4001()
#[tokio::test] async fn disconnect_with_requests_in_flight()                // pending → Error::Disconnected; exactly one Disconnected { code: 1000, remote: false } (Review Focus 2)
#[tokio::test] async fn dropping_last_socket_closes_with_1000()             // fake.sent_frames() ends with Frame::Close { code: 1000, .. } (Review Focus 3)
#[tokio::test] async fn reconnect_reuses_last_session_and_status()          // connect(session, false); server close; reconnect() → the second URL has status=false and the session's current token
#[tokio::test] async fn reconnect_before_connect_is_not_connected()
#[tokio::test] async fn lagging_receiver_does_not_block_the_socket()        // event_capacity 2, push 5 events, never read → ping() Ok; the receiver then sees Lagged
#[test]        fn socket_debug_shows_no_token()
```

- [ ] **Step 2: Run them and see them fail.** Run `cargo test -p nakama-client socket::`.
- [ ] **Step 3: Implement `Socket`, `driver::drive` and `ensure_session_fresh`.**
  - The driver is one `tokio::select!` loop over the incoming stream, the command channel and timers.
  - Pending requests live in a `HashMap<String, oneshot::Sender<Result<Envelope, Error>>>`.
  - The broadcast send ignores the "no receivers" error.
- [ ] **Step 4: Run the checks and see them pass.** Run `cargo test -p nakama-client` and clippy. Both should be green.
- [ ] **Step 5: Commit.** Message: `feat: add the realtime socket and its connection driver`

---

### Task 4: Heartbeat

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/socket/driver.rs`, `crates/nakama-client/Cargo.toml` (dev-dependency `tokio` with `test-util`, `macros` and `rt`)

**Interfaces:**
- Consumes: `driver::drive`, `close_code::HEARTBEAT_FAILURE`.
- Produces the heartbeat behaviour inside `drive`, with nothing new in the public API. It follows nakama-cpp `NRtClient::heartbeat`:
  - The driver sends a `Ping` only when a full `heartbeat_interval` has passed with nothing sent.
  - If no `Pong` arrives within the next interval, it closes with `Frame::Close { code: 4000, reason: "Heartbeat failure" }` and emits `Disconnected { code: 4000, reason: "Heartbeat failure", remote: false }`.
  - Any frame sent resets the idle clock.
  - `heartbeat_interval: None` turns all of this off.
  - `Socket::ping()` waits for its pong for at most `heartbeat_interval`, or `request_timeout` when the heartbeat is off. A missing pong then triggers the same 4000 closure.

- [ ] **Step 1: Write the failing tests.** They call `drive` directly with fake halves, under `#[tokio::test(start_paused = true)]`.

```rust
async fn idle_interval_sends_one_ping()              // advance 5 s → exactly one Ping sent
async fn recent_send_postpones_the_ping()            // send at t=4 s → no Ping at t=5 s; one at t=9 s
async fn missing_pong_closes_with_4000()             // no Pong → at t=10 s Close{4000,"Heartbeat failure"} sent and Disconnected{4000, remote:false}
async fn pong_keeps_connection_alive()               // responder answers pings → still connected at t=60 s
async fn heartbeat_none_never_pings()                // advance 60 s → no Ping
async fn explicit_ping_without_pong_closes_with_4000()
```

- [ ] **Step 2: Run them and see them fail.** Run `cargo test -p nakama-client socket::driver`.
- [ ] **Step 3: Implement** with `tokio::time::Instant` and a `sleep_until` arm in the select loop.
- [ ] **Step 4: Run the checks and see them pass.** Run `cargo test -p nakama-client`. It should be green.
- [ ] **Step 5: Update `PARITY.md`.** In `ping`, set the Rust cell to `` `Socket::ping` `` and the Test cell to `` `src/socket/driver.rs::tests::idle_interval_sends_one_ping` ``. In `pong`, set the Rust cell to `` `Socket::ping` (reply) `` and the Test cell to `` `src/socket/mod.rs::tests::reply_resolves_the_request_with_its_cid` ``. Mark both `done`, and in `error` set the Rust cell to `` `Error::Realtime`, `RealtimeEvent::Error` `` with the realtime-error test from Task 3, then mark it `done` too. Run `cargo xtask parity`. It should pass.
- [ ] **Step 6: Commit.** Message: `feat: add the realtime socket heartbeat`

---

### Task 5: Matches and matchmaker

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/socket/matches.rs`
- Modify: `PARITY.md`

**Interfaces:**
- Consumes: `Socket::request`, `Socket::send_unacked`.
- Produces these methods. Each returns `impl Future<Output = Result<_, Error>> + Send + use<>`.

  | Method | Returns |
  |---|---|
  | `create_match(&self, name: &str)` (empty `name` means unnamed) | `realtime::Match` |
  | `join_match(&self, match_id: &str, metadata: HashMap<String, String>)` | `realtime::Match` |
  | `join_match_by_token(&self, token: &str, metadata: HashMap<String, String>)` | `realtime::Match` |
  | `leave_match(&self, match_id: &str)` | `()` |
  | `send_match_data(&self, match_id: &str, op_code: i64, data: &[u8], presences: &[realtime::UserPresence], reliable: bool)` (sent unacked) | `()` |
  | `add_matchmaker(&self, min_count: i32, max_count: i32, query: &str, string_properties: HashMap<String, String>, numeric_properties: HashMap<String, f64>, count_multiple: Option<i32>)` | `realtime::MatchmakerTicket` |
  | `remove_matchmaker(&self, ticket: &str)` | `()` |

  Each method's rustdoc names its nakama-cpp counterpart.

- [ ] **Step 1: Write the failing tests.** Each one asserts the exact envelope the fake received and the typed result. For example:

```rust
#[tokio::test] async fn create_match_sends_name_and_returns_match()        // sent[0].message == MatchCreate { name: "arena" }; reply Match { match_id: "m1", .. } → Ok(m.match_id == "m1")
#[tokio::test] async fn join_match_by_id_and_by_token_use_the_oneof()      // MatchJoin { id: Some(match_join::Id::MatchId("m1")), metadata } and Id::Token("t")
#[tokio::test] async fn leave_match_resolves_on_ack()                      // the reply is an envelope with the same cid and message None
#[tokio::test] async fn send_match_data_sends_every_field_without_cid()    // cid == "", MatchDataSend { match_id, op_code: 7, data, presences, reliable: true }
#[tokio::test] async fn add_matchmaker_sends_every_field()                 // count_multiple: Some(2) → Some(Int32Value { value: 2 }); None → None
#[tokio::test] async fn remove_matchmaker_resolves_on_ack()
#[tokio::test] async fn match_not_found_is_error_realtime()                // reply Error { code: 4 } → Error::Realtime { code: MatchNotFound, .. }
```

- [ ] **Step 2: Run them and see them fail.** Then **Step 3: implement.** Then **Step 4: run the checks and see them pass:** `cargo test -p nakama-client` is green.
- [ ] **Step 5: Update `PARITY.md`.** Mark these rows `done`:
  - `match_create`, `match`, `match_join`, `match_leave`, `match_data_send`, `matchmaker_add`, `matchmaker_ticket`, `matchmaker_remove`. Their Rust cells name the methods.
  - `match_data`, `match_presence_event`, `matchmaker_matched`. Their Rust cells are `` `RealtimeEvent::MatchData` `` and so on, with the Task 3 dispatch test.

  Each Test cell names a test from Step 1. Run `cargo xtask parity`. It should pass.
- [ ] **Step 6: Commit.** Message: `feat: add realtime match and matchmaker requests`

---

### Task 6: RPC, status and notifications

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/socket/social.rs`
- Modify: `PARITY.md`

**Interfaces:**
- Consumes: `Socket::request`.
- Produces:

  | Method | Returns | Sent as |
  |---|---|---|
  | `rpc(&self, id: &str, payload: &str, http_key: &str)` (empty strings stay unset) | `api::Rpc` | `api::Rpc` |
  | `follow_users(&self, user_ids: &[&str], usernames: &[&str])` | `realtime::Status` | |
  | `unfollow_users(&self, user_ids: &[&str])` | `()` | |
  | `update_status(&self, status: Option<&str>)` (`None` means appear offline) | `()` | `StatusUpdate { status: None }` when `None` |

- [ ] **Step 1: Write the failing tests:** `rpc_sends_id_payload_and_http_key`, `follow_users_sends_ids_and_usernames`, `unfollow_users_resolves_on_ack`, `update_status_none_clears_status`, `update_status_some_sends_string_value`, `rpc_function_not_found_is_error_realtime`. Each one asserts the exact envelope and the result, as in Task 5.
- [ ] **Step 2: Run them and see them fail.** Then **Step 3: implement.** Then **Step 4: run the checks and see them pass:** `cargo test -p nakama-client` is green.
- [ ] **Step 5: Update `PARITY.md`.** Mark these rows `done`:
  - `rpc`, `status`, `status_follow`, `status_unfollow`, `status_update`;
  - `status_presence_event`, whose Rust cell is `RealtimeEvent::StatusPresence`;
  - `notifications`, whose Rust cell is `RealtimeEvent::Notifications`.

  Add a dispatch test `push_notifications_is_broadcast` in `socket/mod.rs`. Run `cargo xtask parity`. All 21 rows in scope should now be `done`.
- [ ] **Step 6: Commit.** Message: `feat: add realtime rpc, status and notifications`

---

### Task 7: Live realtime tests

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/tests/realtime_lifecycle.rs`, `tests/realtime_match.rs`, `tests/realtime_social.rs`, `tests/realtime_logs.rs`
- Modify: `crates/nakama-client/tests/common/mod.rs`, `tests/server/main.go`, `crates/nakama-client/Cargo.toml` (dev-dependencies `tracing-subscriber` and `tracing-log`), `PARITY.md`

**Interfaces:**
- Consumes: the whole `Socket` API.
- Produces:
  - `clientrpc.session_disconnect`, a new RPC in `tests/server/main.go`. It calls `nk.SessionDisconnect` on the caller's `RUNTIME_CTX_SESSION_ID`.
  - `common::connected_socket(protocol: Protocol) -> (Client, Session, Socket)`.

- [ ] **Step 1: Write the `#[ignore]` tests.** Each one pins exact values, not just `is_ok()`. They mirror nakama-cpp `integrationtests/src/realtime/`.

| Test | Asserts |
|---|---|
| `realtime_match.rs::create_match` | `Match` has a non-empty `match_id`, `authoritative == false`, `size == 1` |
| `realtime_match.rs::two_players_exchange_match_data` | B joins A's match; A gets a `MatchPresence` whose join is B's user id; B sends op 7 `[1,2,3]` reliable; A receives `MatchData` with op 7, the data and B's presence; leave resolves |
| `realtime_match.rs::matchmaker_pairs_two_users_and_join_by_token` | both get `MatchmakerMatched` with the same token; `join_match_by_token` resolves for both |
| `realtime_match.rs::authoritative_match` | `clientrpc.create_authoritative_match`, then join; `authoritative == true` |
| `realtime_match.rs::json_protocol_round_trip` | the two-player exchange over `Protocol::Json` |
| `realtime_match.rs::join_unknown_match_is_match_not_found` | `Error::Realtime { code: MatchNotFound, .. }` |
| `realtime_social.rs::rpc_echo` | the payload comes back unchanged |
| `realtime_social.rs::rpc_error_is_runtime_function_exception` | the code and message are pinned to what the live server returns |
| `realtime_social.rs::notification_push` | `clientrpc.send_notification` targets B; B gets `Notifications` holding that notification |
| `realtime_social.rs::status_follow_update_unfollow` | A follows B; B's `update_status(Some("busy"))` gives A a `StatusPresence` with status "busy"; unfollow resolves |
| `realtime_lifecycle.rs::reconnect_after_disconnect` | `disconnect()`, then `reconnect()`; `is_connected()` and a ping succeed |
| `realtime_lifecycle.rs::server_side_disconnect` | `clientrpc.session_disconnect` gives `Disconnected { remote: true, .. }` |
| `realtime_lifecycle.rs::double_connect_is_already_connected` | `Error::AlreadyConnected` |
| `realtime_lifecycle.rs::rapid_connect_disconnect` | ten connect/disconnect cycles, no error and no panic |
| `realtime_lifecycle.rs::connect_with_bad_token_is_401` | `Session::restore(<fake_jwt>, "")` connects to `Error::Api { status: 401, .. }` |
| `realtime_lifecycle.rs::connect_refreshes_first` | `auto_refresh_threshold` of 1 day makes the real session "expiring"; connect succeeds and the session token changed |
| `realtime_logs.rs::token_never_logged` | a capturing `tracing` subscriber at `TRACE`, with `tracing_log::LogTracer`; connect, ping, match create and data, disconnect; no captured record contains `session.token()` |

- [ ] **Step 2: Run** `cargo xtask itest`. Every test should pass against the live server. Fix the test or the code until it does, and never loosen an assertion to make it pass.
- [ ] **Step 3: Check token expiry once, by hand.** This is spec §7, and it is not a committed test.
  1. In `tests/server/docker-compose.yml`, change `--session.token_expiry_sec 7200` to `10`.
  2. Recreate the test server, connect a socket, wait 20 s, then `ping()`.
  3. Note whether the socket survived. If it closed, note the close code.
  4. Restore the file so `git diff` is empty, then recreate the server.
  5. Write the finding into the `Socket::connect` rustdoc: either "the socket stays open after the token expires" or "the server closes it with code N".
- [ ] **Step 4: Update `PARITY.md`.** Set each in-scope row's Test cell to the live test that exercises it, wherever one exists. Run `cargo xtask parity`. It should pass.
- [ ] **Step 5: Commit.** Message: `test: add live realtime socket tests`

---

### Task 8: Bevy socket resource, messages and lifecycle

**Implementer:** `bevy-integrator`

**Files:**
- Create: `crates/bevy_nakama/src/socket.rs`, `crates/bevy_nakama/src/realtime_messages.rs`
- Modify: `crates/bevy_nakama/src/lib.rs`, `crates/bevy_nakama/src/resource.rs`, `crates/bevy_nakama/Cargo.toml` (add Bevy feature `bevy_window`; dev-dependency `nakama-client` with `test-util`), `crates/bevy_nakama/tests/` (new `socket.rs`), `crates/bevy_nakama/tests/prelude.rs`

**Interfaces:**
- Consumes: `Socket`, `SocketConfig`, `RealtimeEvent`, `DisconnectInfo`, `FakeSocketTransport`, `Client::create_socket_with_transport`.
- Produces:
  - `#[derive(Resource, Clone)] pub struct NakamaSocket(pub Socket)`, with `Deref<Target = Socket>`.
  - `NakamaPlugin::with_socket_config(self, config: SocketConfig) -> Self`, which defaults to `SocketConfig::default()`.
  - `NakamaPlugin::with_socket(self, socket: Socket) -> Self`. The socket must come from the same `Client`; this is for tests and custom transports.
  - `#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)] pub struct NakamaSystems`. It holds `poll_nakama_tasks`, `forward_session_refreshed`, the socket forwarder and the lifecycle system, all in `PreUpdate`.
  - Bevy messages, each `#[derive(Message, Clone, Debug)]`:
    - `SocketConnected`
    - `SocketDisconnected(pub DisconnectInfo)`
    - `SocketError(pub realtime::Error)`
    - `MatchDataReceived(pub realtime::MatchData)`
    - `MatchPresenceChanged(pub realtime::MatchPresenceEvent)`
    - `MatchmakerMatched(pub realtime::MatchmakerMatched)`
    - `NotificationsReceived(pub realtime::Notifications)`
    - `StatusPresenceChanged(pub realtime::StatusPresenceEvent)`
  - Each message's rustdoc states that systems reading network messages must run every frame. A message lasts about two frames.
  - Prelude additions: `NakamaSocket`, `NakamaSystems`, the eight messages, `SocketConfig`, `Protocol`, `DisconnectInfo`.
- Behaviour:
  - The forwarder drains `socket.events()` with `try_recv` each frame. It writes one message per event and logs `Lagged(n)` at `warn`.
  - The plugin calls `app.add_message::<AppLifecycle>()`, which is idempotent, so `MinimalPlugins` apps work.
  - On `AppLifecycle::WillResume`, if `socket.is_connected()`, the plugin spawns `socket.ping()` detached on `IoTaskPool` and ignores the result. A failure reaches the game as `SocketDisconnected`.
  - The plugin never closes the socket on suspend.

- [ ] **Step 1: Write the failing headless tests** in `crates/bevy_nakama/tests/socket.rs`. They use `MinimalPlugins`, a fake HTTP client and a `FakeSocketTransport` socket passed through `with_socket`.

```rust
#[test] fn minimal_plugins_app_builds_without_window_plugin()      // Review Focus 5: app.update() does not panic
#[test] fn connect_through_task_bridge_emits_socket_connected()    // spawn_nakama_task(socket.connect(&session, true)); update until SocketConnected is read
#[test] fn each_event_becomes_its_message()                        // fake.push each of the six pushes; one message of each type is read
#[test] fn server_close_emits_socket_disconnected_with_info()      // close_from_server(1000, "bye") → SocketDisconnected(DisconnectInfo { code: 1000, reason: "bye", remote: true })
#[test] fn resume_sends_an_immediate_ping()                        // connected; write AppLifecycle::WillResume; update; fake.sent() contains a Ping
#[test] fn resume_while_disconnected_sends_nothing()
#[test] fn socket_request_result_reaches_the_task_entity()         // spawn_nakama_task(socket.create_match("")) → observer receives Ok(Match)
#[test] fn game_system_can_run_after_nakama_systems()              // add_systems(PreUpdate, reader.after(NakamaSystems)) sees the message in the same frame
```

- [ ] **Step 2: Run them and see them fail.** Run `cargo test -p bevy_nakama`.
- [ ] **Step 3: Implement.** The forwarder is one system with a `match` over `RealtimeEvent` that writes through one `MessageWriter` per type. Bundle the writers with `#[derive(SystemParam)]` to stay under the function and argument limits.
- [ ] **Step 4: Run the checks and see them pass.** Run `cargo test -p bevy_nakama` and clippy. Both should be green.
- [ ] **Step 5: Commit.** Message: `feat: add the realtime socket to the Bevy plugin`

---

### Task 9: Two-player example and itest wiring

**Implementer:** `bevy-integrator`

**Files:**
- Create: `crates/bevy_nakama/examples/realtime_match.rs`
- Modify: `xtask/src/itest.rs`, `README.md` (the Testing section lists the example)

**Interfaces:**
- Consumes: Task 8's resource and messages, and the core `Socket` for player two.
- Produces:
  - `cargo run -p bevy_nakama --example realtime_match` runs headless against `127.0.0.1:7350`, like `login`:
    1. Player one authenticates a device and connects through `NakamaSocket`.
    2. Player one creates a match.
    3. Player two is a plain core `Socket` on its own task. It authenticates a second device and joins that match.
    4. Each player sends one match-data message, op 1 with payload `b"hello"`, and waits until it has received the other's. Player one receives through `MatchDataReceived`, player two through its own `events()` receiver.
    5. The example exits with `AppExit::Success`.
  - Any error, or a 30 s timeout, exits with `AppExit::error()`.
  - `xtask/src/itest.rs` runs the examples `login` and `realtime_match` in order, each through one generic `run_example(name: &str)` with the existing timeout.

- [ ] **Step 1: Write the example.** Its doc comment says that the reader systems run every frame, and why.
- [ ] **Step 2: Run the example.** Run `cargo xtask itest`. All live tests pass, then `login`, then `realtime_match` exits 0.
- [ ] **Step 3: Commit.** Message: `feat: add a two-player realtime match example`

---

### Task 10: Phase 3 carry-overs

**Implementer:** `nakama-porter`

**Files:**
- Modify: the file that defines `Client::session_logout` (its rustdoc), `PARITY.md` (the `Unlink` row), `docs/follow-ups.md`

- [ ] **Step 1: Update the `session_logout` rustdoc.** Add this sentence: "If the session is about to expire, it is refreshed first, so `session_refreshed` receivers get the new tokens right before they are revoked; do not persist tokens from that broadcast after calling this method."
- [ ] **Step 2: Fix the `Unlink` PARITY row.** Its Test cell becomes `` `tests/link.rs::unlink_rejects_unconfigured_provider`, `src/client/link/tests.rs::unlink_builds_request` ``. `cargo xtask parity` only requires a non-empty cell. Run it. It should pass.
- [ ] **Step 3: Clean up `docs/follow-ups.md`.** Remove its Phase 3 section. Tasks 8 and 10 shipped each of its items. The `TaskPoolPlugin` note already shipped: it is in `NakamaPlugin`'s rustdoc and in `README.md`.
- [ ] **Step 4: Run every command in `AGENTS.md` → Commands.** All of them should pass.
- [ ] **Step 5: Commit.** Message: `docs: close the phase 3 follow-ups`
