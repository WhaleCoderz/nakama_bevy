# Phase 3a: realtime socket, matches and matchmaker — design

Status: approved by the maintainer on 2026-11-27.
Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` (§5.4, §5.5, §5.6, §5.8 item 3).
Tracker: no issue. The maintainer keeps open items in `docs/follow-ups.md` for now.

## 1. Intent

Phase 3 adds Nakama's realtime socket. The maintainer split it into two deliveries, each with its own plan and PR:

- **3a (this document)** covers the socket itself and everything a multiplayer match needs:
  - connecting, the heartbeat and disconnecting;
  - errors, and reconnecting after the app was in the background on mobile;
  - realtime RPC and status;
  - matches, including match data;
  - the matchmaker and notifications;
  - the Bevy side, and an example with two players in one match.
- **3b (later)** covers chat, parties and streams. It reuses everything 3a builds.

The reason is the project's goal: full Nakama 3.42 parity in a public Bevy crate, mobile first. 3a has to prove the whole realtime shape, both in the core and in Bevy, before 3b repeats it 29 more times.

## 2. Scope

### 2.1 PARITY rows (21, all `Realtime`)

| Area | Rows |
|---|---|
| Connection | `ping`, `pong`, `error` |
| RPC | `rpc` |
| Status | `status`, `status_follow`, `status_unfollow`, `status_update`, `status_presence_event` |
| Matches | `match`, `match_create`, `match_join`, `match_leave`, `match_data`, `match_data_send`, `match_presence_event` |
| Matchmaker | `matchmaker_add`, `matchmaker_ticket`, `matchmaker_remove`, `matchmaker_matched` |
| Notifications | `notifications` |

Every row ends `done`, with its Rust cell and its Test cell filled.

### 2.2 Also in 3a

These are the phase 3 items in `docs/follow-ups.md`. Remove each one from that file when it ships.

- The `session_logout` rustdoc explains the `SessionRefreshed` broadcast that comes just before logout.
- Strengthen `unlink_rejects_unconfigured_provider`, or also cite `unlink_builds_request` in its PARITY row.
- `bevy_nakama`:
  - document that the plugin needs `TaskPoolPlugin`;
  - add a public `SystemSet` for the bridge and the event forwarder, so games can order their systems against them.

### 2.3 Not in 3a

- **Left for 3b:** chat (`channel*`), parties (`party*`), streams (`stream_*`).
- **Left for phase 4:** the REST endpoints related to realtime, such as `ListMatches`, listing and deleting notifications, and REST RPC.
- **Never automatic:** reconnecting, and rejoining matches after a reconnect. The game decides both (parent spec §5.5).
- **Not this crate's job:** client-side match state, prediction or rollback.

## 3. Goals, non-goals, anti-goals

**Goals**
- A game can do all of the following:
  - connect a socket with its session;
  - create, join (by match id or matchmaker token) and leave a match;
  - send and receive match data, reliable or not;
  - see presence changes;
  - use the matchmaker;
  - call realtime RPCs;
  - follow users' status;
  - receive notifications.
- This works in plain async Rust, without Bevy, and in Bevy through messages and the existing task bridge.
- A dead connection is detected and reported with a reason, including on mobile after the app returns from the background.
- Every request method takes every field of its 3.42 proto message.

**Non-goals**: everything in §2.3.

**Anti-goals** (each one makes 3a a failure even if it works):
- A socket request or event that blocks a Bevy frame.
- A token appearing in `Debug`, logs or error text. That includes logs written by dependencies at any level, trace included. The token travels in the socket URL's query string, so this rule covers the URL too.
- Per-request code in `bevy_nakama`. The forwarder maps events to messages, one line per event, as parent spec §5.5 requires; requests go through the generic bridge.
- Events dropped silently. A slow reader that loses events must produce a logged warning.
- A server message the client does not know about, or a malformed frame, that kills the socket. It is logged and skipped.

## 4. Constraints

- Every rule in `AGENTS.md` applies. In particular:
  - `nakama-client` has no Bevy dependency;
  - the TLS stack is rustls 0.23 with `ring` and `webpki-roots`, and `aws-lc-rs` is banned;
  - files stay under 800 lines and functions under 50 lines;
  - no `unsafe`;
  - tests come first;
  - coverage stays at least 80%.
- **The WebSocket library is `tokio-websockets` 0.13**, with `default-features = false` and the features `client`, `ring` (the SHA-1 backend), one RNG backend (builder's choice) and `rustls-bring-your-own-connector`. All of this was verified 2026-11-27.
  - **It logs nothing.** It has no `log` or `tracing` dependency and calls no logging macros.
  - `tokio-tungstenite` 0.30 was rejected: its `tungstenite` 0.30 logs the whole upgrade request, including `GET /ws?token=...`, at trace level (`src/handshake/client.rs:197`). Bevy's `LogPlugin` forwards `log` records into its output.
  - With those features it resolves to rustls 0.23, `ring` and `tokio-rustls` 0.26, with no `aws-lc-rs`.
  - Its error messages never include the URI.
  - A rejected upgrade reports the HTTP status (`upgrade::Error::DidNotSwitchProtocols(u16)`). That lets a 401 be mapped to an authentication error.
  - `cargo deny check` must stay green.
- **TLS.** By default the socket uses the rustls `ClientConfig` from `src/tls.rs`, which HTTP also uses, so the optional `platform-verifier` feature covers sockets too. A game that hands HTTP its own TLS config (`ReqwestTransport::new`, `Client::with_transport`) passes the same config in `SocketConfig`. Building the default config can fail when `platform-verifier` is on; that error is returned by `connect`.
- Socket futures are `Send + 'static` (`+ Send + use<>`), like the HTTP methods, so `spawn_nakama_task` accepts them.
- The socket's background work runs on the client's runtime (`src/runtime.rs`): either the caller's multi-thread tokio runtime or the one the client owns. A game with no tokio runtime still works.
- Connecting is an authenticated call. With auto-refresh on, an expiring session is refreshed before connecting (parent spec §5.4).
- The socket URL is `ws(s)://host:port/ws?token=<url-encoded>&status=<bool>&format=protobuf`. JSON omits `format`. It uses `ws` or `wss` according to `ClientConfig::use_ssl`.

## 5. Approaches considered

- **A. Socket handle with async requests and one event channel (chosen by the maintainer).**
  - A background task owns the WebSocket and matches each response to its request by `cid`.
  - Server-pushed messages go out on one broadcast channel, as the `SessionRefreshed` broadcast from phase 2 does.
  - In Bevy, the socket is a resource, requests go through `spawn_nakama_task`, and one forwarder turns each event into its own Bevy message.
  - It is idiomatic async Rust and works without Bevy.
  - The cost: 3b adds one enum variant and one forwarder line per new event.
- **B. A listener trait like nakama-cpp's (`on_match_data`, ...)** was rejected.
  - The callbacks would run on the socket's thread, outside the game's and Bevy's control.
  - It is awkward for async callers and for tests.
  - It gives Bevy nothing over A.
- **C. Bevy drives the socket each frame, like nakama-cpp's `tick()`,** was rejected.
  - It breaks the Bevy-free core rule.
  - A slow frame would delay heartbeats and cause false disconnects on mobile.

## 6. Design (decided)

### 6.1 Core: `Socket`

- **Creation.** `Client::create_socket(SocketConfig) -> Socket`. `Socket` is cheap to clone, and its clones share one connection. A client can create several sockets.
- **`SocketConfig`** has these fields:

  | Field | Default |
  |---|---|
  | `protocol: Protocol` (`Protobuf` or `Json`) | `Protobuf`, as in nakama-cpp |
  | `heartbeat_interval: Option<Duration>` (`None` turns the heartbeat off) | 5 s, as in nakama-cpp |
  | `request_timeout` | builder's call |
  | `connect_timeout` | builder's call |
  | event channel capacity | builder's call |
  | `tls: Option<Arc<rustls::ClientConfig>>` | `None`, which means the `src/tls.rs` config |

  Its `Debug` holds no secrets.
- **Connecting.**
  - `connect(&Session, create_status: bool)` opens the connection. `create_status` makes the user appear online, which is nakama-cpp's `createStatus`.
  - Calling `connect` on a socket that is already connected or connecting returns an error. It never opens a second connection.
  - `reconnect()` connects again with the last session and `create_status`. The session is refreshed through the client if it is expiring.
  - `disconnect()` closes cleanly. `is_connected()` reports the current state.
- **Requests.** Each outgoing message in scope is an async method whose parameters cover every field of its proto message. The response is matched to the request by `cid`.
  - `create_match`
  - `join_match`, by match id or by matchmaker token, as the proto's `oneof` allows
  - `leave_match`
  - `send_match_data` (`match_id`, `op_code`, `data`, `presences`, `reliable`)
  - `add_matchmaker` (query, min and max count, string and numeric properties, count multiple)
  - `remove_matchmaker`
  - `rpc`
  - `follow_users`, `unfollow_users`, `update_status`

  Two behaviours follow the server:
  - Messages the server acknowledges resolve when the acknowledgement arrives.
  - `match_data_send` has no response, so it resolves once the frame is written.
- **Errors.** `Error` gains these variants. The builder names them.
  - A realtime error (`nakama.realtime.Error`: code, message and context), returned to the request whose `cid` it carries.
  - Not connected.
  - Disconnected. Every request still in flight fails with it when the connection drops.
  - Timeout, which already exists and is reused when a response does not arrive within `request_timeout`.
- **Events.** `Socket::events()` returns a broadcast receiver of `RealtimeEvent`. The enum is `#[non_exhaustive]`, so 3b can add variants without breaking games. Its variants:
  - `Connected`;
  - `Disconnected(DisconnectInfo)`, with the code, reason and whether the server closed the connection;
  - `Error`, for a realtime error that carries no `cid`;
  - `MatchData`, `MatchPresence`, `MatchmakerMatched`, `Notifications`, `StatusPresence`.

  A receiver that falls behind sees `Lagged`. The Bevy forwarder logs it as a warning.
- **Disconnect codes** follow nakama-cpp's `NRtClientDisconnectInfo`:
  - the standard WebSocket close codes;
  - `4000` heartbeat failure;
  - `4001` transport error.
- **Heartbeat**, as in nakama-cpp:
  - The socket sends a `ping` only after a full interval in which it sent nothing else.
  - If the `pong` does not arrive within the next interval, the socket closes with heartbeat failure (4000) and reports `Disconnected`.
- **Wire format.** Protobuf travels as binary frames, through the generated `prost` types. JSON travels as text frames, through the generated `pbjson` serde with proto field names. Decoding ignores unknown fields and enum values, as on the HTTP side.
- **Unknown or malformed frames** are logged at warn level, with no payload and no token, and skipped.
- **Transport seam.** The WebSocket sits behind a small internal trait, like `transport/` for HTTP, so unit tests run against an in-memory fake with no network. The real implementation uses `tokio-websockets` with the TLS config described in §4.

### 6.2 Bevy: `bevy_nakama`

- **The resource.** The plugin inserts a socket resource, named by the builder, created from the client with a `SocketConfig` passed when the plugin is added. It starts unconnected. The game connects with `spawn_nakama_task(socket.connect(&session, true))`, and every request goes through `spawn_nakama_task` the same way.
  - The plugin manages one socket. A game that needs more can create extra core sockets itself.
- **Events become messages.**
  - One forwarder system drains the socket's events each frame and writes one Bevy message type per `RealtimeEvent` variant: connected, disconnected (with its info), error, match data, match presence, matchmaker matched, notifications and status presence.
  - The message types wrap the core types, because Rust's orphan rule forbids deriving Bevy's `Message` on `nakama_client` types. The builder names them.
- **Ordering.** The forwarder and the task bridge run in the public `SystemSet` from §2.2.
- **Missed messages.** A Bevy message lasts about two frames. The rustdoc of every realtime message, and the example, state that the systems reading network messages must run every frame and not be gated by states or run conditions. 3a adds no extra buffering.
- **Mobile lifecycle.**
  - The plugin reads Bevy's `AppLifecycle` messages, which needs Bevy's `bevy_window` feature; enable it in `bevy_nakama`'s Bevy dependency.
  - When the app returns from `Suspended`, the plugin sends a `ping` at once, so a connection the OS killed is reported within one heartbeat interval instead of on the next send.
  - The game sees the disconnected message and calls `reconnect()` if it wants to. The plugin does not close the socket on suspend: the OS decides whether the connection survives.

### 6.3 Example

`crates/bevy_nakama/examples/realtime_match.rs` runs headless, like `login`.

- Two players authenticate with two device ids.
- Player one uses the plugin's socket and creates a match. Player two joins it.
- Each player sends match data that the other receives, and then the example exits with success.
- `cargo xtask itest` runs it after the login example, against the same server.
- How player two runs (for example a plain core socket on a task) is the builder's call. Using the core API directly there also shows that the core works without Bevy.

### 6.4 Tests

- **Unit (fake transport, no network):**
  - responses resolve the request with the matching `cid`, and an unknown `cid` is ignored;
  - each event variant is dispatched;
  - an unknown envelope and a malformed frame are skipped and the socket stays up;
  - a dropped connection fails in-flight requests with the disconnected error and emits `Disconnected`;
  - the heartbeat sends a ping after an idle interval, and a missing pong gives code 4000, tested with paused tokio time;
  - both protocols encode and decode every message in scope;
  - `connect` while connected is rejected;
  - `reconnect` reuses the last session and `create_status`;
  - `Debug` of every socket type and every error shows no token.
- **Live (`#[ignore]`, against the test server).** nakama-cpp's `integrationtests/src/realtime/` is the checklist:
  - `test_rt_create_match`;
  - `test_rt_match`: two sockets exchange data and see presence events;
  - `test_rt_matchmaker`: two users are matched and join by token;
  - `test_authoritative_match`: `clientrpc.create_authoritative_match` and `test_match`;
  - `test_rpc`: echo, plus `clientrpc.rpc_error` pinned to its realtime error code;
  - `test_notifications`: a push through `clientrpc.send_notification`;
  - status follow, update, presence and unfollow;
  - from `test_lifecycle`: reconnect, remote disconnect, double connect, rapid disconnect;
  - a connect with an expiring session refreshes first.

  The live suite runs on protobuf, plus one JSON match-data round trip.

  One more live test installs a capturing `tracing` subscriber at trace level. It also bridges `log` records into that subscriber. The test connects, sends requests and disconnects, then asserts that the session token never appears in any captured record. This is the guard for the anti-goal on tokens in logs.

  `tests/server/main.go` may gain the RPCs these tests need, for example one that makes the server close a socket for the remote-disconnect test.
- **Bevy (headless, `MinimalPlugins`):**
  - the forwarder writes each message type;
  - socket requests come back through `NakamaTaskDone`;
  - resuming after `Suspended` triggers the immediate ping, checked against a fake transport or a core test hook.
- **Coverage:** `cargo xtask coverage` stays at least 80%.

## 7. Left to the builder

- Type, method and module names. Keep the nakama-cpp names in rustdoc and the PARITY cells.
- The default `request_timeout`, `connect_timeout` and event channel capacity.
- Which `tokio-websockets` RNG backend to use, as long as the dependency tree stays free of aws-lc and of logging.
- Whether `RealtimeEvent` payloads use `bytes::Bytes` so that broadcasting match data is cheap.
- Whether to expose the socket's `lang` query parameter. nakama-cpp does not send it; nakama-js does.
- Verify live, then document: whether Nakama 3.42 keeps an open socket after the session token used to connect expires. If it does not, `Disconnected` carries the server's close code and the rustdoc says so.
