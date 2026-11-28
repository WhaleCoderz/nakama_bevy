# Phase 3b: Realtime Chat, Parties and Streams Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish realtime parity with Nakama 3.42 by adding chat, parties and streams. That covers the 29 open `Realtime` rows plus the `ListChannelMessages` and `ListParties` REST endpoints. Each lands in `nakama-client` and surfaces in Bevy through one message per event.

**Architecture:** 3b reuses the 3a socket unchanged.
- **Requests.** Each client message becomes a `Socket` method in a sibling module (`socket/chat.rs`, `socket/party.rs`, `socket/party_members.rs`). It goes through `Socket::request`, which queues the frame at call time.
- **Events.** Each server push becomes a `RealtimeEvent` variant, mapped in `RealtimeEvent::from_push`.
- **REST.** The two endpoints are `Client` methods. `ListChannelMessages` needs a path parameter, so the request pipeline gains a path-expansion step.
- **Bevy.** Each new event gets one newtype message and one forwarder line.

**Tech Stack:**
- Rust 2024 and tokio;
- prost and pbjson, both generated;
- `percent-encoding` 2, already in the tree through `url`;
- Bevy 0.20;
- a Go runtime module in the test server.

**Spec:** `docs/superpowers/specs/2026-11-27-realtime-chat-parties-streams-design.md`. It builds on `docs/superpowers/specs/2026-11-27-realtime-socket-design.md`, whose parent is `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`.

## Global Constraints

- **Crate boundaries.** `nakama-client` must not depend on Bevy. `bevy_nakama` has no per-request code. The forwarder maps each event in one line.
- **Versions.** `edition = "2024"`, `rust-version = "1.97.1"`, Bevy `0.20` with `default-features = false`, Nakama server `3.42.0`.
- **TLS.** rustls `0.23` with `ring` and `webpki-roots`. `aws-lc-rs` and `aws-lc-sys` are banned, and `cargo deny check` stays green.
- **Secrets.** Tokens never appear in `Debug` output, logs or error text. No chat, party or stream field is a credential, so 3b adds no `skip_debug` entry.
- **Proto fields.** Every request method takes every field of its 3.42 proto message.
- **Futures.**
  - Socket methods and `Client` methods return `impl Future<Output = Result<T, Error>> + Send + use<>`.
  - A socket method calls `self.request(..)` before its `async move` block, as `socket/matches.rs` does, so frames leave in call order.
- **Replies and pushes.** A frame with a `cid` is a reply, and a frame without one is a push. A type that travels both ways (spec §6.1) resolves a request when it carries a `cid` and is an event when it does not.
- **Errors.** An unexpected reply goes through `matches::unexpected`, which names only the variant. Its payload never reaches the error.
- **Rustdoc.**
  - Every request method names its nakama-cpp counterpart, or says nakama-cpp has none (for example `update_party`, `list_parties`).
  - Every rule in spec §6.2 and §6.3 goes in the rustdoc of the method it names.
  - Every new Bevy message's rustdoc carries the "Systems reading network messages must run every frame ..." sentence that the 3a messages use.
- **Code shape.**
  - Files stay at 200-400 lines (800 max), and functions under 50 lines.
  - No `unsafe`.
  - The test comes first.
  - Coverage stays at least 80% of lines, excluding `src/generated/` and `xtask/`.
- **Generated code.** Never edit `crates/nakama-client/src/generated/`.
- **Live test server.** It uses stream mode `100`, because modes 0-7 raise their own events. Unique names come from `common::unique`.
- **Checks.**
  - Every task: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, `cargo xtask parity`.
  - Tasks 3, 4, 7 and 9 also run `cargo xtask itest`.
  - Task 10 runs every command in `AGENTS.md` → Commands. Coverage needs `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata`.

## Review Focus

1. **A room name with a space and a non-ASCII character,** such as `café lounge`. Joining, writing and reading the history through `list_channel_messages` all work, so the path parameter is encoded the way the server decodes it (Task 3).
2. **The update and remove quirk.** On a persist failure, Nakama sends an `Error` and then an ack with the same `cid`. The request resolves with the error. The late ack is ignored, raises no event, and does not resolve the next request (Task 1).
3. **`list_channel_messages` with `limit: None`.** The server returns exactly one message. The test pins this, so the rustdoc's warning stays true (Task 3).
4. **`create_party` with `max_size: 0`.** Every join then fails with `Error::Realtime { code: BadInput, .. }` and the message "party full" (Task 7).
5. **Party data over the JSON protocol.** The bytes travel as base64 and arrive unchanged (Task 7).

---

## File structure

| File | Responsibility |
|---|---|
| `crates/nakama-client/src/socket/chat.rs` (+ `chat_tests.rs`) | `ChannelType` and the chat requests |
| `crates/nakama-client/src/socket/party.rs` (+ `party_tests.rs`) | party create, join, leave, close, update and data |
| `crates/nakama-client/src/socket/party_members.rs` (+ `party_members_tests.rs`) | leader actions, join requests and party matchmaking |
| `crates/nakama-client/src/socket/event.rs` | new `RealtimeEvent` variants and `from_push` arms |
| `crates/nakama-client/src/socket/matches.rs` | `message_name` learns the new reply types |
| `crates/nakama-client/src/client/request.rs`, `client/refresh.rs` | path expansion (`expand_path`, `call_at`, `bearer_call_at`) |
| `crates/nakama-client/src/client/chat.rs` | `Client::list_channel_messages` |
| `crates/nakama-client/src/client/party.rs` | `Client::list_parties` |
| `crates/nakama-client/tests/realtime_chat.rs`, `realtime_stream.rs`, `realtime_party.rs` | live `#[ignore]` tests |
| `tests/server/main.go` | RPCs `clientrpc.create_group`, `clientrpc.stream_join`, `clientrpc.stream_send` |
| `crates/bevy_nakama/src/realtime_messages.rs`, `socket.rs`, `resource.rs`, `lib.rs` | 12 messages, forwarder lines, registration, exports |
| `crates/bevy_nakama/examples/realtime_chat.rs` | two-player chat example |

**Areas, for the orchestrator's QA checkpoints:**

| Area | Tasks |
|---|---|
| chat | 1-3 |
| streams | 4 |
| parties | 5-7 |
| Bevy and follow-ups | 8-10, covered by the final QA |

---

### Task 1: Chat requests and events

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/socket/chat.rs`, `crates/nakama-client/src/socket/chat_tests.rs`
- Modify:
  - `crates/nakama-client/src/socket/mod.rs` (`mod chat;`, re-export `ChannelType`)
  - `src/lib.rs` (export `ChannelType`)
  - `src/socket/event.rs`
  - `src/socket/matches.rs` (`message_name`)
  - `src/socket/codec_tests.rs`
  - `src/socket/tests.rs:326`
  - `PARITY.md`

**Interfaces:**
- Consumes: `Socket::request`, `matches::unexpected`.
- Produces:
  - `pub enum ChannelType { Room, DirectMessage, Group }`. It derives `Debug, Clone, Copy, PartialEq, Eq` and is exported as `nakama_client::ChannelType`. It encodes as `ChannelJoin.r#type` 1, 2 and 3, the generated `channel_join::Type` values. `TypeUnspecified` is not exposed.
  - These methods:

    | Method | Returns |
    |---|---|
    | `join_chat(&self, target: &str, channel_type: ChannelType, persistence: Option<bool>, hidden: Option<bool>)` | `realtime::Channel` |
    | `leave_chat(&self, channel_id: &str)` | `()` |
    | `write_chat_message(&self, channel_id: &str, content: &str)` | `realtime::ChannelMessageAck` |
    | `update_chat_message(&self, channel_id: &str, message_id: &str, content: &str)` | `realtime::ChannelMessageAck` |
    | `remove_chat_message(&self, channel_id: &str, message_id: &str)` | `realtime::ChannelMessageAck` |

    `Option<bool>` maps to `Option<pbjson_types::BoolValue>`, and `None` stays unset.
  - `RealtimeEvent::ChannelMessage(api::ChannelMessage)` and `RealtimeEvent::ChannelPresence(realtime::ChannelPresenceEvent)`.

- [ ] **Step 1: Write the failing tests.** Use the `connected(reply)` pattern of `matches_tests.rs`. Each test asserts the exact envelope the fake received and the typed result:

```rust
#[tokio::test] async fn join_chat_sends_every_field_and_returns_channel()  // ChannelJoin { target: "lobby", r#type: 1, persistence: Some(BoolValue { value: false }), hidden: Some(BoolValue { value: true }) }; reply Channel { id: "2...lobby", .. } → Ok
#[tokio::test] async fn join_chat_maps_each_type_and_leaves_flags_unset()  // DirectMessage → 2, Group → 3; None, None → persistence: None, hidden: None
#[tokio::test] async fn leave_chat_resolves_on_ack()                       // ChannelLeave { channel_id: "2...lobby" }; reply message None → Ok(())
#[tokio::test] async fn write_chat_message_returns_ack()                   // ChannelMessageSend { channel_id, content: r#"{"msg":"hi"}"# }; reply ChannelMessageAck { message_id: "m1", .. }
#[tokio::test] async fn update_chat_message_sends_ids_and_content()        // ChannelMessageUpdate { channel_id, message_id: "m1", content }
#[tokio::test] async fn remove_chat_message_sends_ids()                    // ChannelMessageRemove { channel_id, message_id: "m1" }
#[tokio::test] async fn not_joined_is_bad_input()                          // reply Error { code: 3, message: "Must join channel before sending messages" } → Error::Realtime { code: BadInput, .. }
#[tokio::test] async fn unexpected_reply_names_no_payload()                // reply Channel { id: "secret" } to write → Error::Decode("expected a ChannelMessageAck reply, got Channel"), no "secret"
#[tokio::test] async fn error_then_ack_resolves_with_error_and_ignores_ack() // Review Focus 2: the fake answers update with [Error { code: 0 } (cid), ChannelMessageAck (same cid)] → Err(Realtime RuntimeException); no event; the next ping() is Ok
```

  Then make these changes to existing tests:
  - **`event.rs` `from_push_maps_server_pushes_only`.** Add `(M::ChannelMessage(..), "ChannelMessage")` and `(M::ChannelPresenceEvent(..), "ChannelPresence")`. Replace the `ChannelMessage` `is_none` assertion with `M::ChannelJoin(..)`, which is a client-only message.
  - **`socket/tests.rs:326`,** in `unknown_push_and_malformed_frame_keep_socket_up`. It pushes a `ChannelMessage` as its unknown push, so switch it to `Message::ChannelJoin(Default::default())`.
  - **`codec_tests.rs` `every_message`.** Add all nine chat messages, with every field set: `Channel`, `ChannelJoin`, `ChannelLeave`, `ChannelMessage`, `ChannelMessageAck`, `ChannelMessageSend`, `ChannelMessageUpdate`, `ChannelMessageRemove`, `ChannelPresenceEvent`.
- [ ] **Step 2: Run** `cargo test -p nakama-client socket::`. The new tests fail to compile.
- [ ] **Step 3: Implement.**
  - Add the methods in `socket/chat.rs`. Their rustdoc carries the spec §6.2 rules:
    - the sender also receives its own `ChannelMessage` event;
    - the event `code` is 0, 1 or 2;
    - `content` must be a JSON object's text;
    - a DM join sends a notification;
    - `None` flags mean persisted and visible.
  - Add the two event variants with one-line rustdoc each, and `Channel` and `ChannelMessageAck` to `message_name`.
- [ ] **Step 4: Run the per-task checks.** They should all pass.
- [ ] **Step 5: Update `PARITY.md`.** Set these nine rows to `done`:
  - `channel`, `channel_join`, `channel_leave`, `channel_message`, `channel_message_ack`, `channel_message_send`, `channel_message_update`, `channel_message_remove`, `channel_presence_event`.
  - The Rust cells name the method, or the `RealtimeEvent::…` variant for a push. The Test cells name a Step 1 test, or the `from_push` test for a push.
- [ ] **Step 6: Commit.** Message: `feat: add realtime chat requests and events`

---

### Task 2: Path parameters and `list_channel_messages`

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/chat.rs`
- Modify:
  - `crates/nakama-client/src/client/request.rs`
  - `src/client/refresh.rs`
  - `src/client/mod.rs` (`mod chat;`)
  - `crates/nakama-client/Cargo.toml` (`percent-encoding = "2"`)
  - `PARITY.md`

**Interfaces:**
- Consumes: `routes::LIST_CHANNEL_MESSAGES`, whose path is `/v2/channel/{channelId}`.
- Produces:
  - `pub(crate) fn expand_path(template: &str, params: &[(&str, &str)]) -> Result<String, Error>` in `client/request.rs`.
    - It replaces each `{name}` with its value, percent-encoded.
    - Every byte outside RFC 3986 unreserved (`A-Z a-z 0-9 - . _ ~`) is encoded.
    - A placeholder without a value, or a value without a placeholder, is `Error::Internal`.
  - `execute` takes the path as a `&str`.
    - `call` and `call_unit` pass `route.path`, so existing callers do not change.
    - The new `call_at(inner, route, path: &str, query, body, bearer)` and `refresh::bearer_call_at(inner, route, path: &str, query, body, session)` pass an expanded path.
  - `Client::list_channel_messages(&self, session: &Session, channel_id: &str, limit: Option<i32>, forward: Option<bool>, cursor: Option<&str>)` returns `api::ChannelMessageList`.
    - It sends `limit`, `forward` (as `true` or `false`) and `cursor` in the query only when they are `Some`.

- [ ] **Step 1: Write the failing tests.** Write these in `request.rs` tests and in `client/chat.rs` tests, with `FakeHttpTransport` capturing the request:

```rust
#[test] fn expand_path_encodes_each_value()        // expand_path("/v2/channel/{channelId}", &[("channelId", "2...my room/é")]) == Ok("/v2/channel/2...my%20room%2F%C3%A9")
#[test] fn expand_path_keeps_unreserved_bytes()    // "2...lobby" and "a-b_c~d" come back unchanged
#[test] fn expand_path_rejects_a_missing_or_extra_param() // ("/v2/rpc/{id}", &[]) and ("/v2/account", &[("id", "x")]) → Err(Error::Internal(_))
#[tokio::test] async fn list_channel_messages_sends_path_and_query() // GET, Bearer, url ends with "/v2/channel/2...my%20room?limit=10&forward=false&cursor=c1"; body {"messages":[{"message_id":"m1"}],"next_cursor":"n"} → messages[0].message_id == "m1", next_cursor == "n"
#[tokio::test] async fn list_channel_messages_sends_no_query_for_none() // url ends with "/v2/channel/2...lobby" and has no '?'
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::`. The new tests should fail.
- [ ] **Step 3: Implement.**
  - The rustdoc gives spec §6.4's server rules:
    - `limit: None` returns **one** message, and the range is 1-100;
    - `forward: None` means oldest first;
    - only persisted messages are listed;
    - a cursor must be reused with the same `forward`.
  - It also names nakama-cpp `listChannelMessages`.
  - Use `percent_encoding::utf8_percent_encode` with an `AsciiSet` built from `NON_ALPHANUMERIC` minus `-`, `.`, `_` and `~`.
- [ ] **Step 4: Run the per-task checks** and `cargo deny check`. They should pass. `percent-encoding` 2 is already in the lock file through `url`, so the tree gains no new crate.
- [ ] **Step 5: Update `PARITY.md`.** Set `ListChannelMessages` to `done` with `Client::list_channel_messages` and the Step 1 test.
- [ ] **Step 6: Commit.** Message: `feat: add list_channel_messages with path parameters`

---

### Task 3: Live chat tests

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/tests/realtime_chat.rs`
- Modify: `tests/server/main.go`, `crates/nakama-client/tests/common/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes: Tasks 1-2, and `common::{connected_socket, next_event, unique, assert_api_error}`.
- Produces:
  - `clientrpc.create_group`, a new RPC in `main.go`. It takes the payload `{"name": "<name>"}` and calls `nk.GroupCreate` with the caller's `RUNTIME_CTX_USER_ID` as both the owner and the creator, open, with max count 100. It returns `{"group_id": "<id>"}`.
  - `pub async fn no_event<T>(events: &mut broadcast::Receiver<RealtimeEvent>, within: Duration, pick: impl FnMut(RealtimeEvent) -> Option<T>)` in `common`. It panics if `pick` matches an event within `within`.

- [ ] **Step 1: Write the `#[ignore = "needs Nakama server: cargo xtask itest"]` tests.** Each one pins exact values. Room names come from `common::unique`.

| Test | Asserts |
|---|---|
| `room_members_see_presence_and_messages` | A joins room R, then B joins it. A gets a `ChannelPresence` whose join is B's user id. B's `Channel` has `self_` set to B and `presences` contains A. A writes `{"msg":"hi"}`. The ack has `channel_id == channel.id`, `username == A's`, `persistent == Some(true)` and `room_name == R`. **Both** A and B get a `ChannelMessage` with code 0, that content and `sender_id == A's id` |
| `edit_and_remove_arrive_with_codes` | B gets a `ChannelMessage` with code 1 and the new content after `update_chat_message`, then one with code 2 and content `{}` after `remove_chat_message` |
| `leave_raises_presence_leave` | B leaves; A gets a `ChannelPresence` whose leaves contain B |
| `hidden_join_raises_no_presence` | B joins with `hidden: Some(true)`. `no_event` sees no `ChannelPresence` for A within 2 s, and B still receives A's message |
| `unpersisted_message_is_missing_from_history` | A joins with `persistence: Some(false)` and writes. The ack has `persistent == Some(false)`, and the history does not hold that message id |
| `history_lists_in_both_directions_and_pages` | Three messages. `limit 2`, `forward true` returns the first two in order with a non-empty `next_cursor`. That cursor returns the third. `forward false` returns the newest first |
| `history_default_limit_is_one` | Review Focus 3: with `limit: None`, `messages.len() == 1` |
| `history_of_room_with_space_and_non_ascii` | Review Focus 1: room `café lounge <unique>`. Join, write, and the history holds the message id |
| `history_error_cases` | An empty id and `"not-a-channel"` are each pinned with `assert_api_error` to the status and `GrpcCode` the live server returns |
| `direct_message_join_notifies_the_other_user` | B is connected and has not joined. A joins with B's user id as `DirectMessage`. B gets `Notifications` with the DM-request code, pinned live (`NotificationCodeDmRequest`). `user_id_one` and `user_id_two` are A and B in string order |
| `group_chat_join` | `clientrpc.create_group` over A's socket, then `join_chat(group_id, Group)`. `channel.group_id` is the group id |
| `write_without_join_is_bad_input` | `write_chat_message("2...nowhere", ..)` returns `Error::Realtime { code: BadInput, .. }` |
| `json_chat_round_trip` | The room exchange over `Protocol::Json` |

- [ ] **Step 2: Run** `cargo xtask itest`. Every test should pass against the live server. Fix the test or the code until it does, and never loosen an assertion. If the server contradicts spec §6.2, the live behaviour wins: record it in the rustdoc and in the task report.
- [ ] **Step 3: Update `PARITY.md`.** Point the Test cell of each chat row and of `ListChannelMessages` at the live test that exercises it. Run `cargo xtask parity`. It should pass.
- [ ] **Step 4: Commit.** Message: `test: add live realtime chat tests`

---

### Task 4: Stream events and live stream tests

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/tests/realtime_stream.rs`
- Modify: `crates/nakama-client/src/socket/event.rs`, `src/socket/codec_tests.rs`, `tests/server/main.go`, `PARITY.md`

**Interfaces:**
- Consumes: `common::{connected_socket, next_event, no_event, unique}` (Task 3).
- Produces:
  - `RealtimeEvent::StreamData(realtime::StreamData)` and `RealtimeEvent::StreamPresence(realtime::StreamPresenceEvent)`. Their rustdoc says that only server code joins a user to a stream and sends to it, and that `StreamData.sender` is empty when the server runtime sent the data.
  - These RPCs in `main.go`. Both read `RUNTIME_CTX_USER_ID` and `RUNTIME_CTX_SESSION_ID` as `rpcSessionDisconnect` does, and both use stream mode `100` with empty subject and subcontext:

    | RPC | Payload | Calls |
    |---|---|---|
    | `clientrpc.stream_join` | `{"label": "<l>", "hidden": <bool>}` | `nk.StreamUserJoin(100, "", "", label, userID, sessionID, hidden, false, "")` |
    | `clientrpc.stream_send` | `{"label": "<l>", "data": "<d>", "reliable": <bool>}` | `nk.StreamSend(100, "", "", label, data, nil, reliable)` |

- [ ] **Step 1: Write the failing tests.**
  - In `from_push_maps_server_pushes_only`, add `StreamData` and `StreamPresenceEvent`.
  - In `every_message`, add `StreamData` (with `stream`, `sender`, `data` and `reliable` set) and `StreamPresenceEvent`.
  - Add these live `#[ignore]` tests. Every RPC goes through `socket.rpc`, because the session id exists only over the socket.

| Test | Asserts |
|---|---|
| `second_member_raises_stream_presence` | A joins label L, then B joins it. A gets a `StreamPresence` with `stream.mode == 100` and `stream.label == L`, and joins containing B's user id |
| `stream_send_delivers_data` | A joins, then `stream_send` sends `"hello"` with `reliable: true`. A gets `StreamData` with mode 100, label L, `data == "hello"`, `reliable == true` and `sender == None` |
| `hidden_join_raises_no_presence` | B joins hidden. `no_event` sees no `StreamPresence` for A within 2 s |
| `json_stream_round_trip` | `stream_send_delivers_data` over `Protocol::Json` |

- [ ] **Step 2: Run** `cargo test -p nakama-client`. The unit tests should fail.
- [ ] **Step 3: Implement** the two variants and their `from_push` arms.
- [ ] **Step 4: Run** the per-task checks and `cargo xtask itest`. They should all pass.
- [ ] **Step 5: Update `PARITY.md`.** Set `stream_data` and `stream_presence_event` to `done`, with the `RealtimeEvent::…` Rust cells and the live tests.
- [ ] **Step 6: Commit.** Message: `feat: add realtime stream events`

---

### Task 5: Party lifecycle, data and updates

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/socket/party.rs`, `crates/nakama-client/src/socket/party_tests.rs`
- Modify: `crates/nakama-client/src/socket/mod.rs`, `src/socket/event.rs`, `src/socket/matches.rs` (`message_name`), `src/socket/codec_tests.rs`, `PARITY.md`

**Interfaces:**
- Consumes: `Socket::request`, `matches::unexpected`.
- Produces:
  - These methods. Every one is a request with a `cid`:

    | Method | Returns |
    |---|---|
    | `create_party(&self, open: bool, max_size: i32, label: &str, hidden: bool)` | `realtime::Party` |
    | `join_party(&self, party_id: &str)` | `()` |
    | `leave_party(&self, party_id: &str)` | `()` |
    | `close_party(&self, party_id: &str)` | `()` |
    | `update_party(&self, party_id: &str, label: &str, open: bool, hidden: bool)` | `()` |
    | `send_party_data(&self, party_id: &str, op_code: i64, data: &[u8])` | `()` |

    `send_party_data` is a request and resolves on the server's ack. It does not use `send_unacked`.
  - These `RealtimeEvent` variants: `Party(realtime::Party)`, `PartyClose(realtime::PartyClose)`, `PartyData(realtime::PartyData)`, `PartyPresence(realtime::PartyPresenceEvent)`, `PartyUpdate(realtime::PartyUpdate)`.
    - The `Party` rustdoc says the event means the user joined, and that the snapshot omits `hidden` and `label`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[tokio::test] async fn create_party_sends_every_field_and_returns_party()  // PartyCreate { open: true, max_size: 4, label: r#"{"mode":"duo"}"#, hidden: false }; reply Party { party_id: "p1.nakama", .. } → Ok
#[tokio::test] async fn join_leave_and_close_resolve_on_empty_ack()       // PartyJoin / PartyLeave / PartyClose { party_id: "p1.nakama" }; reply message None → Ok(())
#[tokio::test] async fn update_party_sends_every_field()                  // PartyUpdate { party_id, label: "{}", open: false, hidden: true }
#[tokio::test] async fn send_party_data_is_a_request_with_cid()           // cid non-empty; PartyDataSend { party_id, op_code: 7, data: vec![1, 2, 3] }; resolves on the ack
#[tokio::test] async fn party_full_is_bad_input()                         // reply Error { code: 3, message: "Error joining party: party full" } → Error::Realtime { code: BadInput, message, .. } with that message
#[tokio::test] async fn party_reply_resolves_and_party_push_is_an_event() // create_party's reply (cid) resolves it and raises no event; a Party push (no cid) yields RealtimeEvent::Party
#[tokio::test] async fn party_close_and_update_pushes_are_events()        // pushes without cid yield RealtimeEvent::PartyClose and RealtimeEvent::PartyUpdate
```

  Then extend the existing tests:
  - Add the five pushes to `from_push_maps_server_pushes_only`.
  - Add these to `every_message`, each with every field set: `PartyCreate`, `PartyJoin`, `PartyLeave`, `PartyClose`, `PartyUpdate`, `PartyDataSend`, `Party`, `PartyData`, `PartyPresenceEvent`.
- [ ] **Step 2: Run** `cargo test -p nakama-client socket::`. The new tests should fail.
- [ ] **Step 3: Implement.**
  - Each method's rustdoc carries its spec §6.3 rules:
    - `create_party`: the `max_size` 0 trap, the label rules, and the meaning of `open`;
    - `update_party`: it replaces the whole set;
    - `send_party_data`: it reaches everyone but the sender;
    - `join_party`: it resolves before the snapshot arrives;
    - every method: party ids are opaque, and errors are `BadInput`.
  - Add `Party` to `message_name`.
  - `create_party`, `join_party`, `leave_party`, `close_party` and `send_party_data` name their nakama-cpp counterparts. nakama-cpp's `createParty` takes no `label` or `hidden`. `update_party` says nakama-cpp has none.
- [ ] **Step 4: Run the per-task checks.** They should all pass.
- [ ] **Step 5: Update `PARITY.md`.** Set these rows to `done`, with unit-test cells:
  - `party`, `party_create`, `party_join`, `party_leave`, `party_close`, `party_update`, `party_data`, `party_data_send`, `party_presence_event`.
- [ ] **Step 6: Commit.** Message: `feat: add realtime party lifecycle, data and updates`

---

### Task 6: Party members, join requests and matchmaking

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/socket/party_members.rs`, `crates/nakama-client/src/socket/party_members_tests.rs`
- Modify: `crates/nakama-client/src/socket/mod.rs`, `src/socket/event.rs`, `src/socket/matches.rs` (`message_name`), `src/socket/codec_tests.rs`, `PARITY.md`

**Interfaces:**
- Consumes: `Socket::request`, `matches::unexpected`.
- Produces:
  - These methods. A `presence` argument is cloned whole into the message:

    | Method | Returns |
    |---|---|
    | `promote_party_member(&self, party_id: &str, presence: &realtime::UserPresence)` | `()` |
    | `accept_party_member(&self, party_id: &str, presence: &realtime::UserPresence)` | `()` |
    | `remove_party_member(&self, party_id: &str, presence: &realtime::UserPresence)` | `()` |
    | `list_party_join_requests(&self, party_id: &str)` | `realtime::PartyJoinRequest` |
    | `add_matchmaker_party(&self, party_id: &str, min_count: i32, max_count: i32, query: &str, string_properties: HashMap<String, String>, numeric_properties: HashMap<String, f64>, count_multiple: Option<i32>)` | `realtime::PartyMatchmakerTicket` |
    | `remove_matchmaker_party(&self, party_id: &str, ticket: &str)` | `()` |

    `add_matchmaker_party` uses the parameter order of `add_matchmaker`, which is spec §6.3's design call.
  - These `RealtimeEvent` variants: `PartyLeader(realtime::PartyLeader)`, `PartyJoinRequest(realtime::PartyJoinRequest)`, `PartyMatchmakerTicket(realtime::PartyMatchmakerTicket)`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[tokio::test] async fn promote_accept_and_remove_send_the_full_presence() // PartyPromote / PartyAccept / PartyRemove { party_id, presence: Some(presence("u2")) }; empty ack → Ok(())
#[tokio::test] async fn list_party_join_requests_returns_the_reply()      // PartyJoinRequestList { party_id }; reply PartyJoinRequest { presences: [u2] } → Ok
#[tokio::test] async fn add_matchmaker_party_sends_every_field()         // PartyMatchmakerAdd { party_id, min_count: 2, max_count: 4, query: "*", string/numeric properties, count_multiple: Some(Int32Value { value: 2 }) }; None → None; reply ticket "t1"
#[tokio::test] async fn remove_matchmaker_party_sends_the_ticket()        // PartyMatchmakerRemove { party_id, ticket: "t1" }
#[tokio::test] async fn leader_only_is_bad_input()                        // reply Error { code: 3, message: "Error promoting new party leader: party leader only" } → Error::Realtime { code: BadInput, .. }
#[tokio::test] async fn join_request_reply_and_push_split_by_cid()        // the list reply (cid) resolves it with no event; a push (no cid) yields RealtimeEvent::PartyJoinRequest
#[tokio::test] async fn matchmaker_ticket_reply_and_push_split_by_cid()   // the same for PartyMatchmakerTicket
#[tokio::test] async fn unexpected_reply_names_no_payload()               // reply Party { label: "secret" } to list → Error::Decode naming "Party", no "secret"
```

  Then extend the existing tests:
  - Add `PartyLeader`, `PartyJoinRequest` and `PartyMatchmakerTicket` to `from_push_maps_server_pushes_only`.
  - Add these to `every_message`: `PartyPromote`, `PartyLeader`, `PartyAccept`, `PartyRemove`, `PartyJoinRequestList`, `PartyJoinRequest`, `PartyMatchmakerAdd`, `PartyMatchmakerRemove`, `PartyMatchmakerTicket`.
- [ ] **Step 2: Run** `cargo test -p nakama-client socket::`. The new tests should fail.
- [ ] **Step 3: Implement.**
  - The rustdoc carries spec §6.3's rules:
    - which actions are leader-only;
    - which presence fields are required;
    - `add_matchmaker_party`'s count rules;
    - any membership change cancels the party's tickets;
    - `remove_party_member` on a pending request rejects it silently.
  - Add `PartyJoinRequest` and `PartyMatchmakerTicket` to `message_name`.
- [ ] **Step 4: Run the per-task checks.** They should all pass.
- [ ] **Step 5: Update `PARITY.md`.** Set these rows to `done`:
  - `party_promote`, `party_leader`, `party_accept`, `party_remove`, `party_join_request_list`, `party_join_request`, `party_matchmaker_add`, `party_matchmaker_remove`, `party_matchmaker_ticket`.
  - All 29 realtime rows in scope are now `done`.
- [ ] **Step 6: Commit.** Message: `feat: add realtime party members and matchmaking`

---

### Task 7: `list_parties` and live party tests

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/party.rs`, `crates/nakama-client/tests/realtime_party.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes: Tasks 5-6, and `common::{connected_socket, next_event, no_event, unique}`.
- Produces: `Client::list_parties(&self, session: &Session, limit: Option<i32>, open: Option<bool>, query: Option<&str>, cursor: Option<&str>)`, which returns `api::PartyList`.
  - It calls GET `/v2/party` with `bearer_call`.
  - It sends `limit`, `open`, `query` and `cursor` in the query only when they are `Some`.
  - Its rustdoc gives spec §6.4's rules and says nakama-cpp has no counterpart.

- [ ] **Step 1: Write the failing tests.**
  - First, this unit test in `client/party.rs`:

```rust
#[tokio::test] async fn list_parties_sends_every_query_field()  // GET, Bearer, url ends with "/v2/party?limit=5&open=true&query=%2Blabel.mode%3Aduo&cursor=c1"; body {"parties":[{"party_id":"p1.nakama","open":true}],"cursor":"n"} → decoded
```

  - Then these live `#[ignore]` tests. A, B and C are three users, each on their own socket. `presence(B)` is B's presence as it appears in an event.

| Test | Asserts |
|---|---|
| `open_party_join_gives_snapshot_and_presence` | A creates `(open true, max 2, "", false)`. The reply has the leader and `presences == [A]`. B's `join_party` returns `Ok(())`. B then gets a `Party` event with the party id and leader A, and A gets a `PartyPresence` whose joins hold B |
| `closed_party_request_then_accept` | A creates a closed party. B's join returns `Ok(())`. A gets a `PartyJoinRequest` push holding B, and `list_party_join_requests` returns B too. After `accept_party_member`, B gets a `Party` event |
| `rejected_request_gets_no_event` | B asks to join a closed party. A calls `remove_party_member` with B's request presence. `no_event` sees no `Party` or `PartyClose` for B within 2 s |
| `removed_member_gets_party_close` | B is in A's open party. A removes B. B gets a `PartyClose` with the party id, and A gets a `PartyPresence` whose leaves hold B |
| `promote_pushes_leader_and_old_leader_loses_rights` | `promote_party_member(B)` sends A and B a `PartyLeader` with B's presence. Then A's `close_party` returns `Error::Realtime { code: BadInput, .. }` with a message containing `party leader only` |
| `party_data_reaches_others_not_the_sender` | B sends op 3 with `[9, 8]`. A gets `PartyData { op_code: 3, data: [9, 8], presence: B }`. `no_event` sees no `PartyData` for B within 2 s |
| `update_party_pushes_to_everyone` | `update_party(label r#"{"mode":"duo"}"#, open true, hidden false)` gives A and B a `PartyUpdate` with that label |
| `hidden_party_with_label_is_rejected` | `update_party(.., hidden true)` with a non-empty label returns `BadInput` |
| `matchmaker_ticket_reaches_members_and_is_removed` | With A and B in an open party, `add_matchmaker_party(id, 2, 2, "*", ..)` returns a non-empty ticket, and B gets a `PartyMatchmakerTicket` holding it. `remove_matchmaker_party` returns `Ok(())` |
| `membership_change_drops_tickets` | A one-member party adds a ticket. B joins, and neither A nor B gets a ticket event within 2 s. `remove_matchmaker_party(ticket)` is then the error the live server returns, pinned |
| `two_parties_are_matched` | One-member parties of A and C each call `add_matchmaker_party(2, 2, "*")`. Both get `MatchmakerMatched`, and each user's `party_id` is set to their own party |
| `close_party_pushes_to_all` | A closes the party, and A and B each get a `PartyClose` |
| `max_size_zero_rejects_every_join` | Review Focus 4: after `create_party(true, 0, "", false)`, B's join returns `BadInput` with a message containing `party full` |
| `leave_party_when_not_a_member_still_acks` | The result is pinned to what the live server returns (spec §7) |
| `list_parties_finds_open_by_label_and_never_hidden` | A creates an open party labelled `{"tag":"<unique>"}` and a hidden one. Polling `list_parties(Some(10), Some(true), Some("+label.tag:<unique>"), None)` for up to 5 s finds the open one, and the hidden one never appears |
| `json_party_data_round_trip` | Review Focus 5: `party_data_reaches_others_not_the_sender` over `Protocol::Json` |

- [ ] **Step 2: Run** `cargo test -p nakama-client` (the unit test fails), then implement `list_parties`.
- [ ] **Step 3: Run** the per-task checks and `cargo xtask itest`. Every test should pass against the live server. Never loosen an assertion. Where the server contradicts spec §6.1 or §6.3, the live behaviour wins: record it in the rustdoc and in the task report.
- [ ] **Step 4: Update `PARITY.md`.** Set `ListParties` to `done`, and point the Test cell of every party row at its live test. Run `cargo xtask parity`. It should pass.
- [ ] **Step 5: Commit.** Message: `feat: add list_parties and live realtime party tests`

---

### Task 8: Bevy messages for chat, party and stream events

**Implementer:** `bevy-integrator`

**Files:**
- Modify:
  - `crates/bevy_nakama/src/realtime_messages.rs`
  - `src/socket.rs` (`SocketWriters`, `write`)
  - `src/resource.rs` (`add_message`)
  - `src/lib.rs` (exports and prelude)
  - `tests/socket.rs`
  - `tests/prelude.rs`
  - `docs/follow-ups.md`

**Interfaces:**
- Consumes: the 12 new `RealtimeEvent` variants (Tasks 1, 4, 5, 6) and `nakama_client::ChannelType`.
- Produces: these Bevy messages. Each derives `Message, Clone, Debug` and wraps its core type in a newtype:

  | Message | Wraps |
  |---|---|
  | `ChannelMessageReceived` | `api::ChannelMessage` |
  | `ChannelPresenceChanged` | `realtime::ChannelPresenceEvent` |
  | `StreamDataReceived` | `realtime::StreamData` |
  | `StreamPresenceChanged` | `realtime::StreamPresenceEvent` |
  | `PartyJoined` | `realtime::Party` |
  | `PartyLeaderChanged` | `realtime::PartyLeader` |
  | `PartyClosed` | `realtime::PartyClose` |
  | `PartyJoinRequested` | `realtime::PartyJoinRequest` |
  | `PartyMatchmakerTicketReceived` | `realtime::PartyMatchmakerTicket` |
  | `PartyDataReceived` | `realtime::PartyData` |
  | `PartyPresenceChanged` | `realtime::PartyPresenceEvent` |
  | `PartyUpdated` | `realtime::PartyUpdate` |

  All of them are exported from the crate root and the prelude, along with `ChannelType` from `nakama_client`.

- [ ] **Step 1: Write the failing tests** in `tests/socket.rs`, using its `harness`, `connect`, `update_until` and `seen` helpers:

```rust
#[test] fn each_chat_party_and_stream_event_becomes_its_message() // push the 12 wire messages without cid → seen::<T>(app) == 1 for each of the 12 types
#[test] fn lagging_receiver_logs_a_warning_and_keeps_forwarding()  // SocketConfig { event_capacity: 2, .. } via with_socket_config; push 5 events before the first update → a captured warn record "missed {n} realtime socket events" with n > 0; the last pushed event still arrives as its message
#[test] fn with_socket_config_reaches_the_plugin_socket()         // with_socket_config(SocketConfig { protocol: Protocol::Json, .. }) → fake.connects()[0].url has no "format=protobuf"
```

  `tests/prelude.rs` names the 12 types and `ChannelType::Room` through the prelude.
- [ ] **Step 2: Run** `cargo test -p bevy_nakama`. The tests should fail to compile.
- [ ] **Step 3: Implement.**
  - Add one `SocketWriters` field and one `write` arm per message.
  - `#[derive(SystemParam)]` in Bevy 0.20 folds more than 16 fields into nested tuples (`bevy_ecs_macros-0.20.0/src/lib.rs`, `derive_system_param_impl`), so the 20 writers stay in one struct.
  - Register each message in `resource.rs` next to the 3a ones.
  - To capture the warning, install a capturing `tracing` subscriber for the test, for example with `tracing::subscriber::with_default`. The implementer chooses how.
- [ ] **Step 4: Run the per-task checks.** They should all pass.
- [ ] **Step 5:** Remove the item "Add tests for the Bevy forwarder's `Lagged` warning and for `NakamaPlugin::with_socket_config`" from `docs/follow-ups.md`.
- [ ] **Step 6: Commit.** Message: `feat: forward chat, party and stream events as Bevy messages`

---

### Task 9: Chat example

**Implementer:** `bevy-integrator`

**Files:**
- Create: `crates/bevy_nakama/examples/realtime_chat.rs`
- Modify: `crates/bevy_nakama/examples/realtime_match.rs`, `xtask/src/itest.rs` (`EXAMPLES`), `docs/follow-ups.md`

**Interfaces:**
- Consumes: Task 8's messages, `Socket::{join_chat, write_chat_message}` and `Client::list_channel_messages`.
- Produces: `cargo run -p bevy_nakama --example realtime_chat`. It exits with success against the live server.

- [ ] **Step 1: Write the example,** headless as `realtime_match` is, following spec §6.7:
  1. Two device users join one room whose name is unique to the run, for example through a timestamp suffix.
  2. Player one writes on the plugin's `NakamaSocket`. Player two, on a core `Socket` driven from a task, receives the `ChannelMessage`.
  3. Both read it back with `list_channel_messages(.., Some(10), Some(false), None)`. Each history must contain the message id.
  4. Both call `disconnect()`, and then the example writes `AppExit::Success`.
  5. Any error, or 30 s without finishing, writes `AppExit::error()`.

  The example's systems read messages every frame, and its header comment says so.
- [ ] **Step 2:** In `realtime_match.rs`, call `disconnect()` on both sockets and wait for them before writing `AppExit::Success`. Remove that item from `docs/follow-ups.md`.
- [ ] **Step 3:** Set `EXAMPLES` in `xtask/src/itest.rs` to `["login", "realtime_match", "realtime_chat"]`.
- [ ] **Step 4: Run** the per-task checks and `cargo xtask itest`. Both examples should exit with success.
- [ ] **Step 5: Commit.** Message: `feat: add the realtime chat example`

---

### Task 10: Phase 3b follow-ups and definition of done

**Implementer:** `nakama-porter`

**Files:**
- Modify:
  - `crates/nakama-client/src/transport/socket.rs` (the close-contract rustdoc on `SocketTransport`)
  - `crates/nakama-client/Cargo.toml` (dev-dependency `tokio`)
  - `crates/nakama-client/tests/account.rs`
  - `docs/follow-ups.md`

**Interfaces:** none new.

- [ ] **Step 1: Fix the close contract.** In its rustdoc, the socket drops the stream half first, then calls `poll_close` on the sink for at most one second, then drops the sink. The fact comes from `socket/driver.rs`.
- [ ] **Step 2: Pin tokio.** Change the dev-dependency to `tokio = { version = "1.47", features = [...] }`, keeping the current features. The driver tests use `task::coop::poll_proceed`, which arrived in 1.47.
- [ ] **Step 3: Settle `delete_account_then_get_account_fails`.**
  1. Run it ten times with `cargo xtask itest`.
  2. Read why a 401 can happen. `get_account` uses `bearer_call`, which refreshes the session and retries after a 401.
  3. If the status is the same on every run, assert that status.
  4. Otherwise, the spec §2.2 design call applies: accept 401 and 404, with a comment that names the race.
- [ ] **Step 4: Tidy `docs/follow-ups.md`.** Remove the item "Redact party join tokens in Debug", because no 3b message carries a token. Remove every shipped item, and then the empty "Phase 3b" section.
- [ ] **Step 5: Run every command** in `AGENTS.md` → Commands, including `cargo deny check`, `cargo xtask coverage` (at least 80%) and `cargo xtask commits main`. They should all pass, and `cargo xtask parity` should show no `todo` row among the 31 in scope.
- [ ] **Step 6: Commit.** Message: `chore: close the phase 3b follow-ups`
