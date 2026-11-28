# Phase 4 data half: Storage, Leaderboards, Tournaments, RPC and the Rest Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring the remaining 18 non-purchase REST endpoints to Nakama 3.42 parity: storage, leaderboards, tournaments, RPC, event, matchmaker stats and match listing. Move 4a's `list_groups` to a request struct.

**Architecture:**
- **One shared query builder.** It turns request structs into query pairs. `list_groups` is the first method to use it, then every long list method.
- **New `Client` methods** in focused modules under `crates/nakama-client/src/client/`, on the existing request pipeline: `bearer_call`, `bearer_call_at`, `bearer_call_unit_at`, `call_at` and `expand_path`.
- **RPC with the HTTP key.** It bypasses the bearer path and sends the key as HTTP Basic credentials. The key lives in a redacting `HttpKey` type.
- **Bevy.** Nothing changes. Bevy reaches every `Client` method through the generic bridge.

**Tech Stack:**
- Rust 2024 and tokio;
- prost 0.14 and pbjson 0.9, both generated;
- the Docker Nakama 3.42 test server, with its Go runtime module in `tests/server/main.go`.

**Spec:** `docs/superpowers/specs/2026-11-28-data-storage-leaderboards-tournaments-rpc-design.md`. Its parent is `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`.

## Global Constraints

- **Crate boundaries.** `nakama-client` must not depend on Bevy, and `bevy_nakama` has no per-endpoint code.
- **Versions.** `edition = "2024"`, `rust-version = "1.97.1"`, Bevy `0.20` with `default-features = false`, Nakama server `3.42.0`.
- **TLS.** rustls `0.23` with `ring` and `webpki-roots`. `aws-lc-rs` and `aws-lc-sys` are banned, and `cargo deny check` stays green.
- **Secrets.**
  - Tokens and the HTTP key never appear in `Debug` output, logs, error text or a URL.
  - The HTTP key travels only in `Authorization: Basic base64("<key>:")`, never in the `http_key` query parameter (spec §4).
- **Proto fields.** Every method takes every field of its 3.42 proto request.
- **Futures.** Every `Client` method returns `impl Future<Output = Result<T, Error>> + Send + use<>`. It clones the session and builds its query, path and body before the `async move`, as `client/chat.rs` does.
- **Method shape** (spec §6.1-§6.2):
  - **Request structs.** `list_groups`, `list_tournaments`, `list_matches`, `list_leaderboard_records` and `list_tournament_records` take the generated request struct. Every other method takes positional `&str`, `&[&str]` and `Option<T>` arguments.
  - **Keys sent.** A `None`, an empty `String` and an empty `Vec` send no key. A `Some(v)` is always sent, `Some(0)` and `Some(false)` included. A repeated field sends one key per element.
  - **Key order.** Keys use proto field names, in proto field order. Path fields are excluded. The only exception is `list_groups`, which keeps 4a's key order (Task 1).
  - **Bodies.** Writes take the generated body struct. Storage takes a `Vec` of the item type.
  - **Empty replies.** A `google.protobuf.Empty` reply resolves to `()`.
  - **Paths.** Every path id goes through `expand_path`.
- **Auth path.**
  - Every new method uses the bearer helpers, which refresh a token that is about to expire and resend once after a 401.
  - The exception is `rpc_with_http_key`. It has no session, sends Basic auth with the key, and never refreshes or resends.
- **Rustdoc.**
  - Every method names its nakama-cpp counterpart from `PARITY.md`'s nakama-cpp column, or says nakama-cpp has none.
  - Every server rule a live test pins goes into the rustdoc of the method it concerns. That includes every fact the spec marks *confirm live*. A rule taken from source instead says "from the 3.42 source" and cites the file.
- **Code shape.**
  - Files stay at 200-400 lines (800 max), and functions under 50 lines.
  - No `unsafe`.
  - The test comes first.
  - Coverage stays at least 80% of lines, excluding `src/generated/` and `xtask/`.
- **Generated code.** Never edit `crates/nakama-client/src/generated/`.
- **Live tests.**
  - Every test uses fresh device accounts (`common::device_session`) and unique names (`common::unique`).
  - Leaderboards, tournaments and matches are server-global. Each test creates its own and asserts membership by id, never a global count.
  - Errors are pinned with `common::assert_api_error_message`: exact status, gRPC code and message.
  - Never loosen an assertion to make it pass. Where the server contradicts the spec, the live behaviour wins: record it in the rustdoc and in the task report.
- **Checks.**
  - Every task runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, `cargo xtask parity` and `cargo xtask itest`.
  - Task 7 runs every command in `AGENTS.md` → Commands. Coverage needs `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata`.

## Review Focus

1. **A storage value comes back re-serialised.** PostgreSQL stores the value as JSONB, so a written `{"hp":10}` may read back as `{"hp": 10}`. Tests and the rustdoc compare parsed JSON, never text (Task 3).
2. **An RPC payload with quotes, a backslash, a newline and non-ASCII text,** such as `{"msg":"olá \"mundo\"\\\n"}`. It reaches the echo RPC and comes back byte-identical, which shows the JSON-string wrapping escapes correctly (Task 2).
3. **A leaderboard id with a space and a `%`.** Write and list both reach the right leaderboard, so the path encoding holds (Task 4).
4. **A score above 2^53,** such as `9_007_199_254_740_993`. It survives pbjson's string form of `int64` in both directions (Task 4).
5. **`HttpKey::new("")` and a wrong key.** Both get the server's pinned 401, and neither one falls back to some other auth (Task 2).

---

## File structure

| File | Responsibility |
|---|---|
| `crates/nakama-client/src/client/query.rs` | `Query`, the shared builder of query pairs |
| `crates/nakama-client/src/client/group.rs` | `list_groups` moves to `api::ListGroupsRequest` |
| `crates/nakama-client/src/client/rpc.rs` | `rpc`, `rpc_with_http_key`, `HttpKey` |
| `crates/nakama-client/src/client/storage.rs` | the 4 storage methods, the two permission enums and their `StorageObject` accessors |
| `crates/nakama-client/src/client/leaderboard.rs` | the 4 leaderboard methods |
| `crates/nakama-client/src/client/tournament.rs` | the 6 tournament methods |
| `crates/nakama-client/src/client/event.rs` | `event` |
| `crates/nakama-client/src/client/match_list.rs` | `list_matches`, `get_matchmaker_stats` |
| `crates/nakama-client/src/client/mod.rs`, `src/lib.rs`, `src/api.rs` | `mod` lines and re-exports |
| `crates/nakama-client/tests/rpc.rs`, `storage.rs`, `leaderboards.rs`, `tournaments.rs`, `event_and_matches.rs` | live `#[ignore]` tests |
| `crates/nakama-client/tests/common/mod.rs` | shared live helpers |
| `tests/server/main.go` | the new `clientrpc.create_leaderboard` |
| `PARITY.md`, `docs/follow-ups.md`, `README.md` | tracking and docs |

---

### Task 1: Request-struct queries and `list_groups`

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/query.rs`
- Modify:
  - `crates/nakama-client/src/client/mod.rs`;
  - `crates/nakama-client/src/client/group.rs`;
  - `crates/nakama-client/tests/groups.rs`;
  - `crates/nakama-client/tests/common/mod.rs` (the `lgroups` helper);
  - `docs/follow-ups.md`.

**Interfaces:**
- Produces `pub(crate) struct Query`, a builder that consumes itself:

```rust
impl Query {
    pub(crate) fn new() -> Self;
    pub(crate) fn optional(self, key: &'static str, value: Option<impl ToString>) -> Self; // None → no key
    pub(crate) fn text(self, key: &'static str, value: &str) -> Self;                      // "" → no key
    pub(crate) fn repeated(self, key: &'static str, values: &[String]) -> Self;            // one key per element
    pub(crate) fn into_pairs(self) -> Vec<(&'static str, String)>;                         // insertion order
}
```

- Changes `list_groups(&self, session: &Session, request: api::ListGroupsRequest) -> api::GroupList`.

**Ruling on key order.** `list_groups` keeps 4a's key order: `name`, `lang_tag`, `members`, `open`, `limit`, `cursor`. Spec §6.2 requires the struct form to send the same query as the old method. Keeping the order keeps 4a's unit-test URL byte-identical.

**Empty `name` and `lang_tag`.** The struct's `name` and `lang_tag` are `String`, so an empty value now sends no key. The old `Some("")` sent an empty key. Spec §6.2 asks for a live check of what 3.42 does with that empty key. Step 4 pins it, and the rustdoc states the result.

- [ ] **Step 1: Write the failing unit tests:**

```rust
// client/query.rs
#[test] fn query_skips_none_and_empty_and_keeps_zero_and_false()
// Query::new().optional("limit", Some(0)).optional("open", Some(false)).optional::<i32>("members", None)
//   .text("name", "").text("cursor", "c").repeated("owner_ids", &["a".into(), "b".into()]).into_pairs()
//   == [("limit","0"),("open","false"),("cursor","c"),("owner_ids","a"),("owner_ids","b")]

// client/group.rs (replace 4a's two list_groups tests)
#[tokio::test] async fn list_groups_sends_every_filter()
// ListGroupsRequest{name:"Clã%", lang_tag:"pt", members:Some(5), open:Some(false), limit:Some(10), cursor:"c1"}
//   → GET, Bearer, url ends "/v2/group?name=Cl%C3%A3%25&lang_tag=pt&members=5&open=false&limit=10&cursor=c1"
#[tokio::test] async fn list_groups_sends_no_query_for_default()   // Default::default() → no '?' in the url
#[tokio::test] async fn list_groups_sends_zero_and_false()         // members:Some(0), open:Some(false) → url ends "/v2/group?members=0&open=false"
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::query client::group`. It should fail to compile.
- [ ] **Step 3: Implement `Query` and the new `list_groups`.**
  - Keep every rule 4a pinned in the `list_groups` rustdoc: filter combinations, order, paging caveats and error codes.
  - Change the rustdoc examples to the struct form.
  - Leave 4a's other helpers (`user_query`, `page_query`) as they are.
- [ ] **Step 4: Move the live tests to the struct form, and pin the empty key.**
  - Change every `list_groups` call in `tests/groups.rs`, and change `common::lgroups`.
  - Keep every assertion unchanged.
  - Add `empty_name_and_lang_tag_keys_mean_no_filter` to `tests/groups.rs`:
    1. Create a fresh group.
    2. Send the raw `GET /v2/group?name=&lang_tag=&limit=1` through the public `transport::ReqwestTransport`, with `Authorization: Bearer <session.token()>`.
    3. Expect 200 with one group. A filter on an empty name would match no group, so a non-empty page shows the empty key means "no filter".
    4. If the server answers otherwise, pin that answer, and write the difference into the rustdoc (spec §6.2).
- [ ] **Step 5: Remove the `list_groups` filter-struct item** from `docs/follow-ups.md` ("Before the first crates.io release").
- [ ] **Step 6: Run the per-task checks.** They should pass, and every 4a live group test should still pass.
- [ ] **Step 7: Commit.** Message: `refactor: take a request struct in list_groups`

---

### Task 2: RPC and `HttpKey`

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/rpc.rs`, `crates/nakama-client/tests/rpc.rs`
- Modify:
  - `crates/nakama-client/src/client/mod.rs`;
  - `crates/nakama-client/src/lib.rs` (re-export `HttpKey`);
  - `crates/nakama-client/src/client/request.rs` (only if the key needs a new auth path there);
  - `PARITY.md`;
  - `docs/follow-ups.md`.

**Interfaces:**
- Consumes: `routes::RPC_FUNC` (generated, `POST /v2/rpc/{id}`, `RouteAuth::Bearer`), `bearer_call_at`, `call_at` and `expand_path`.
- Produces:
  - `pub struct HttpKey(String)`, re-exported as `nakama_client::HttpKey`:
    - `HttpKey::new(key: impl Into<String>) -> Self`;
    - a `Debug` that prints exactly `HttpKey(<redacted>)`;
    - no `Display`;
    - a crate-private accessor for the request layer.
  - `rpc(&self, session: &Session, id: &str, payload: Option<&str>) -> api::Rpc`. It goes through the bearer helpers.
  - `rpc_with_http_key(&self, http_key: &HttpKey, id: &str, payload: Option<&str>) -> api::Rpc`. It takes no session, and sends no refresh and no resend.
  - Both send `Some(p)` as the JSON string literal of `p`, and send no body for `None` (spec §6.7).
  - The tests of Tasks 4-6 create their fixtures through `rpc`.

**How the key reaches the header** is the implementer's choice: a `RouteAuth` variant, or a per-call `Authorization` override. Leave a one-line comment at the chosen spot saying that the generated `RPC_FUNC` route stays `Bearer` for the session method, and that the key method picks its auth at call time.

- [ ] **Step 1: Write the failing unit tests** in `client/rpc.rs`:

```rust
#[tokio::test] async fn rpc_posts_payload_as_json_string()   // POST, Bearer, url ends "/v2/rpc/clientrpc.rpc"; json_body == json!("{\"a\":1}"); reply {"payload":"{\"a\":1}"} → rpc.payload == "{\"a\":1}"
#[tokio::test] async fn rpc_encodes_the_id()                 // id "my rpc/x" → url ends "/v2/rpc/my%20rpc%2Fx"
#[tokio::test] async fn rpc_sends_no_body_for_none()         // request body is None
#[tokio::test] async fn rpc_with_http_key_uses_basic_auth()  // Authorization == "Basic ZGVmYXVsdGh0dHBrZXk6" for HttpKey::new("defaulthttpkey"); url contains neither "http_key" nor "defaulthttpkey"
#[tokio::test] async fn rpc_with_http_key_never_resends()    // fake answers 401: Err(Error::Api{status:401,..}) and exactly one request was sent
#[tokio::test] async fn http_key_stays_out_of_debug()        // format!("{:?}", HttpKey::new("s3cret")) == "HttpKey(<redacted>)"; format!("{:?}", captured_request) does not contain "s3cret"
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::rpc`. The new tests should fail.
- [ ] **Step 3: Implement the Interfaces block.**
  - The rustdoc of `HttpKey` and of `rpc_with_http_key` says three things: the key is a server secret, the method is for dedicated servers and tools, and the key must never ship in a game client.
- [ ] **Step 4: Write the live `#[ignore]` tests** in `tests/rpc.rs`. The key is the server default, `defaulthttpkey` (*confirm live*).

| Test | Asserts |
|---|---|
| `rpc_echoes_through_the_session` | `clientrpc.rpc` with `{"hello":"world"}` returns the payload. The exact echo is pinned |
| `rpc_echoes_through_the_http_key` | Same with `HttpKey::new("defaulthttpkey")` and no session |
| `bad_http_keys_are_rejected` | Review Focus 5: `HttpKey::new("wrong")` and `HttpKey::new("")` both get 401 `HTTP key invalid`, pinned |
| `none_payload_reaches_the_function` | `rpc(.., None)` returns what the echo gets for an empty payload, pinned |
| `payload_escaping_round_trips` | Review Focus 2: `{"msg":"olá \"mundo\"\\\n"}` comes back byte-identical |
| `rpc_errors_surface_as_api_errors` | `clientrpc.rpc_error` gives its pinned status, code and message. An unknown id gives its pinned answer |

- [ ] **Step 5: Run the per-task checks.** Put each pinned fact in the rustdoc.
- [ ] **Step 6: Update the docs.**
  - Set the `RpcFunc` row in `PARITY.md` to `done`. Its Rust cell names both methods.
  - Remove the `RpcFunc` auth item under "Phase 4" in `docs/follow-ups.md`. It is that heading's only item, so remove the heading too.
- [ ] **Step 7: Commit.** Message: `feat: add REST RPC with a session or the HTTP key`

---

### Task 3: Storage

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/storage.rs`, `crates/nakama-client/tests/storage.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`, `crates/nakama-client/src/api.rs` (re-export the enums), `PARITY.md`

**Interfaces:**
- Consumes: `routes::{WRITE_STORAGE_OBJECTS, READ_STORAGE_OBJECTS, LIST_STORAGE_OBJECTS, DELETE_STORAGE_OBJECTS}` and Task 1's `Query`.
- Produces:
  - **Methods**, all with `session: &Session` first:
    - `write_storage_objects(objects: Vec<api::WriteStorageObject>) -> api::StorageObjectAcks`: `PUT /v2/storage`, body `{"objects": [...]}`;
    - `read_storage_objects(object_ids: Vec<api::ReadStorageObjectId>) -> api::StorageObjects`: `POST /v2/storage`, body `{"object_ids": [...]}`;
    - `list_storage_objects(collection: &str, user_id: Option<&str>, limit: Option<i32>, cursor: Option<&str>) -> api::StorageObjectList`: `GET /v2/storage/{collection}`, query `user_id`, `limit`, `cursor`;
    - `delete_storage_objects(object_ids: Vec<api::DeleteStorageObjectId>) -> ()`: `PUT /v2/storage/delete`, body `{"object_ids": [...]}`.
  - **Permission enums**, reachable as `nakama_client::api::StoragePermissionRead` (`NoRead = 0`, `OwnerRead = 1`, `PublicRead = 2`) and `nakama_client::api::StoragePermissionWrite` (`NoWrite = 0`, `OwnerWrite = 1`). Each has `From<_> for i32`.
  - **Accessors:** `impl api::StorageObject { pub fn permission_read(&self) -> Option<StoragePermissionRead>; pub fn permission_write(&self) -> Option<StoragePermissionWrite> }`. They return `None` for an unknown number.

- [ ] **Step 1: Write the failing unit tests:**

```rust
#[tokio::test] async fn write_storage_objects_puts_the_objects()
// PUT "/v2/storage", Bearer; json_body == {"objects":[{"collection":"saves","key":"slot1","value":"{\"hp\":10}","permission_read":2,"permission_write":1}]}
//   for permission_read: Some(StoragePermissionRead::PublicRead.into()), permission_write: Some(StoragePermissionWrite::OwnerWrite.into());
//   reply {"acks":[{"collection":"saves","key":"slot1","version":"v1","user_id":"u1"}]} → acks[0].version == "v1"
#[tokio::test] async fn read_storage_objects_posts_the_ids()   // POST "/v2/storage"; json_body == {"object_ids":[{"collection":"c","key":"k","user_id":"u"}]}
#[tokio::test] async fn list_storage_objects_encodes_collection_and_query() // GET, url ends "/v2/storage/my%20saves?user_id=u1&limit=10&cursor=c1"; all None → url ends "/v2/storage/my%20saves"
#[tokio::test] async fn delete_storage_objects_puts_to_delete() // PUT "/v2/storage/delete"; json_body == {"object_ids":[{"collection":"c","key":"k","version":"v"}]}
#[test] fn storage_permissions_convert_both_ways()             // PublicRead → 2, OwnerWrite → 1; StorageObject{permission_read:2,permission_write:0,..} → Some(PublicRead), Some(NoWrite); 7 → None
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::storage`. The new tests should fail.
- [ ] **Step 3: Implement the Interfaces block.** Each method's rustdoc carries the facts pinned in Step 5.
- [ ] **Step 4: Write the live `#[ignore]` tests** in `tests/storage.rs`. A and B are fresh users, and each test uses a `unique` collection.

| Test | Asserts |
|---|---|
| `write_then_read_round_trips` | Review Focus 1: the ack version is non-empty. Read returns A's object with that version, and its `value` parses to the same JSON |
| `version_guards_writes` | A stale `version` and `"*"` on an existing object each get their pinned error. The right version writes, with a new version |
| `value_must_be_a_json_object` | `[1]`, `5`, `"x"` and `not json` each get their pinned error |
| `permissions_control_other_readers` | B reads A's public object but not A's owner-only one, pinned as omission or error. A write with `None` permissions reads back as `OwnerRead` / `OwnerWrite` (*confirm live*) |
| `no_write_blocks_client_updates` | After a write with `NoWrite`, A's next write to it gets its pinned answer |
| `list_pages_every_object_once` | Three objects in a collection, `limit: Some(1)` with the cursor followed: 3 distinct keys and an empty last cursor. `user_id: None` lists public objects across users (*confirm live*). The limit range and default are pinned |
| `delete_respects_version` | A wrong version gets its pinned error. The right one deletes, a read then omits the object, and a second delete is pinned |

- [ ] **Step 5: Run the per-task checks.** Put each pinned fact in the rustdoc.
- [ ] **Step 6: Update `PARITY.md`.** Set the 4 storage rows to `done`, then run `cargo xtask parity`.
- [ ] **Step 7: Commit.** Message: `feat: add the storage endpoints`

---

### Task 4: Leaderboards

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/leaderboard.rs`, `crates/nakama-client/tests/leaderboards.rs`
- Modify:
  - `crates/nakama-client/src/client/mod.rs`;
  - `tests/server/main.go`;
  - `tests/server/README.md` (list the new RPC);
  - `crates/nakama-client/tests/common/mod.rs`;
  - `PARITY.md`.

**Interfaces:**
- Consumes:
  - `routes::{WRITE_LEADERBOARD_RECORD, LIST_LEADERBOARD_RECORDS, LIST_LEADERBOARD_RECORDS_AROUND_OWNER, DELETE_LEADERBOARD_RECORD}`;
  - Task 1's `Query`;
  - Task 2's `rpc`.
- Produces (all with `session: &Session` first):
  - `write_leaderboard_record(leaderboard_id: &str, record: api::write_leaderboard_record_request::LeaderboardRecordWrite) -> api::LeaderboardRecord`: `POST /v2/leaderboard/{leaderboardId}`, the record as the body;
  - `list_leaderboard_records(request: api::ListLeaderboardRecordsRequest) -> api::LeaderboardRecordList`: `GET /v2/leaderboard/{leaderboardId}`, query `owner_ids`, `limit`, `cursor`, `expiry`;
  - `list_leaderboard_records_around_owner(leaderboard_id: &str, owner_id: &str, limit: Option<u32>, expiry: Option<i64>, cursor: Option<&str>) -> api::LeaderboardRecordList`: `GET /v2/leaderboard/{leaderboardId}/owner/{ownerId}`, query `limit`, `expiry`, `cursor`;
  - `delete_leaderboard_record(leaderboard_id: &str) -> ()`: `DELETE /v2/leaderboard/{leaderboardId}`.
- Also produces:
  - **The test RPC `clientrpc.create_leaderboard`.** Its JSON payload is `{"id": string (required), "authoritative": bool = false, "sort_order": "desc", "operator": "best", "reset_schedule": ""}`. It calls `nk.LeaderboardCreate` and returns `{"leaderboard_id": id}`. Follow `rpcCreateTournament`'s style.
  - **The helper** `common::create_leaderboard(client: &Client, session: &Session, settings: serde_json::Value) -> String`.

- [ ] **Step 1: Write the failing unit tests:**

```rust
#[tokio::test] async fn write_leaderboard_record_posts_the_record()
// POST, Bearer, url ends "/v2/leaderboard/lb%201"; json_body == {"score":"100","subscore":"5","metadata":"{\"k\":1}","operator":"BEST"}
//   (pbjson's proto3 JSON form of int64 and enum; Step 4 proves the server accepts it)
#[tokio::test] async fn list_leaderboard_records_builds_path_and_query()
// {leaderboard_id:"lb 1", owner_ids:["a","b"], limit:Some(10), cursor:"c", expiry:Some(0)} → GET, url ends "/v2/leaderboard/lb%201?owner_ids=a&owner_ids=b&limit=10&cursor=c&expiry=0"
#[tokio::test] async fn around_owner_encodes_both_ids()   // ("lb","u 1",Some(5),Some(10),Some("c")) → url ends "/v2/leaderboard/lb/owner/u%201?limit=5&expiry=10&cursor=c"
#[tokio::test] async fn delete_leaderboard_record_deletes() // DELETE, url ends "/v2/leaderboard/lb", no body
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::leaderboard`. The new tests should fail.
- [ ] **Step 3: Implement the methods, the test RPC and the helper.**
- [ ] **Step 4: Write the live `#[ignore]` tests** in `tests/leaderboards.rs`. Each test creates its own leaderboard.

| Test | Asserts |
|---|---|
| `operators_change_the_second_write` | For each of `BEST`, `SET`, `INCREMENT` and `DECREMENT`: a second write's effect on the stored score is pinned, and so is `NO_OVERRIDE` against the leaderboard's operator |
| `big_scores_survive` | Review Focus 4: `9_007_199_254_740_993` reads back exactly |
| `unknown_and_authoritative_are_rejected` | A write to an unknown id gets its pinned answer, and so does a write to an `authoritative: true` leaderboard |
| `owner_records_and_paging` | Three users write. `owner_ids: [A]` puts A in `owner_records`, and whether A is also in `records` is pinned. `limit: Some(1)` visits all 3 once, and the last `next_cursor` is empty |
| `around_owner_lists_neighbours` | The neighbours of the middle user are pinned, and so is the answer for an owner with no record |
| `delete_removes_own_record` | The record is gone after the delete. A delete on an authoritative leaderboard gets its pinned answer |
| `encoded_leaderboard_id_round_trips` | Review Focus 3: a leaderboard whose id has a space and a `%` takes a write and lists it |

- [ ] **Step 5: Run the per-task checks.** `cargo xtask itest` rebuilds the test server. Put each pinned fact in the rustdoc.
- [ ] **Step 6: Update `PARITY.md`.** Set the 4 leaderboard rows to `done`.
- [ ] **Step 7: Commit.** Message: `feat: add the leaderboard endpoints`

---

### Task 5: Tournaments

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/tournament.rs`, `crates/nakama-client/tests/tournaments.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`, `crates/nakama-client/tests/common/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes:
  - `routes::{JOIN_TOURNAMENT, LIST_TOURNAMENTS, WRITE_TOURNAMENT_RECORD, LIST_TOURNAMENT_RECORDS, LIST_TOURNAMENT_RECORDS_AROUND_OWNER, DELETE_TOURNAMENT_RECORD}`;
  - Task 1's `Query`, Task 2's `rpc`;
  - the existing `clientrpc.create_tournament`. Its defaults are `authoritative: true`, `join_required: true`, `max_num_score: 3` and `category: 1`, so writing tests pass `"authoritative": false`.
- Produces (all with `session: &Session` first):
  - `join_tournament(tournament_id: &str) -> ()`: `POST /v2/tournament/{tournamentId}/join`;
  - `list_tournaments(request: api::ListTournamentsRequest) -> api::TournamentList`: `GET /v2/tournament`, query `category_start`, `category_end`, `start_time`, `end_time`, `limit`, `cursor`;
  - `write_tournament_record(tournament_id: &str, record: api::write_tournament_record_request::TournamentRecordWrite) -> api::LeaderboardRecord`: `PUT /v2/tournament/{tournamentId}`;
  - `list_tournament_records(request: api::ListTournamentRecordsRequest) -> api::TournamentRecordList`;
  - `list_tournament_records_around_owner(tournament_id: &str, owner_id: &str, limit: Option<u32>, expiry: Option<i64>, cursor: Option<&str>) -> api::TournamentRecordList`;
  - `delete_tournament_record(tournament_id: &str) -> ()`;
  - the helper `common::create_tournament(client: &Client, session: &Session, settings: serde_json::Value) -> String`.

- [ ] **Step 1: Write the failing unit tests.** They mirror Task 4's, with these specifics:

```rust
#[tokio::test] async fn join_tournament_posts_to_join()        // POST, url ends "/v2/tournament/t%201/join", no body
#[tokio::test] async fn list_tournaments_sends_every_filter()
// {category_start:Some(1), category_end:Some(10), start_time:Some(0), end_time:Some(2_000_000_000), limit:Some(5), cursor:"c"}
//   → GET, url ends "/v2/tournament?category_start=1&category_end=10&start_time=0&end_time=2000000000&limit=5&cursor=c"; Default → no '?'
#[tokio::test] async fn write_tournament_record_puts()          // PUT, url ends "/v2/tournament/t1"; json_body == {"score":"7","operator":"INCREMENT"}
#[tokio::test] async fn tournament_record_lists_and_delete_use_their_routes() // list: "/v2/tournament/t1?owner_ids=a&limit=2"; around: "/v2/tournament/t1/owner/u1?limit=3"; delete: DELETE "/v2/tournament/t1"
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::tournament`. The new tests should fail.
- [ ] **Step 3: Implement the Interfaces block.**
- [ ] **Step 4: Write the live `#[ignore]` tests** in `tests/tournaments.rs`:

| Test | Asserts |
|---|---|
| `join_is_required_before_a_write` | A write before the join gets its pinned answer. After the join it writes, and a second join is pinned |
| `list_filters_by_category_and_time` | Two tournaments in different categories. The filter keeps the test's own in-range tournament and drops its out-of-range one, by id. The no-filter result for a fresh tournament, the limit range and the cursor are pinned (spec §6.5) |
| `category_range_is_pinned` | `create_tournament` with `category: 127` works. With `128`, its answer is pinned (spec §6.9: 0-127, *confirm live*) |
| `write_limits_are_enforced` | With `max_num_score: 1`, the second write is pinned. A tournament whose `start_time` is in the future is pinned |
| `records_list_around_owner_and_delete` | These follow the leaderboard tests: owner records, around-owner neighbours, and delete, all pinned |

- [ ] **Step 5: Run the per-task checks.** Put each pinned fact in the rustdoc.
- [ ] **Step 6: Update `PARITY.md`.** Set the 6 tournament rows to `done`.
- [ ] **Step 7: Commit.** Message: `feat: add the tournament endpoints`

---

### Task 6: Event, matchmaker stats and match listing

**Implementer:** `nakama-porter`

**Files:**
- Create:
  - `crates/nakama-client/src/client/event.rs`;
  - `crates/nakama-client/src/client/match_list.rs`;
  - `crates/nakama-client/tests/event_and_matches.rs`.
- Modify: `crates/nakama-client/src/client/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes:
  - `routes::{EVENT, GET_MATCHMAKER_STATS, LIST_MATCHES}`;
  - Task 1's `Query`, Task 2's `rpc`;
  - the existing `clientrpc.create_authoritative_match`;
  - the socket's `create_match` for relayed matches.
- Produces (all with `session: &Session` first):
  - `event(event: api::Event) -> ()`: `POST /v2/event`;
  - `get_matchmaker_stats() -> api::MatchmakerStats`: `GET /v2/matchmaker/stats`;
  - `list_matches(request: api::ListMatchesRequest) -> api::MatchList`: `GET /v2/match`, query `limit`, `authoritative`, `label`, `min_size`, `max_size`, `query`.

- [ ] **Step 1: Write the failing unit tests:**

```rust
#[tokio::test] async fn event_posts_the_struct()            // POST "/v2/event", Bearer; json_body == {"name":"level_up","properties":{"level":"3"}}
#[tokio::test] async fn get_matchmaker_stats_gets()        // GET "/v2/matchmaker/stats"; reply {"ticket_count":2} → stats.ticket_count == 2
#[tokio::test] async fn list_matches_sends_every_filter()
// {limit:Some(10), authoritative:Some(false), label:Some("l"), min_size:Some(0), max_size:Some(4), query:Some("+label.mode:duo")}
//   → url ends "/v2/match?limit=10&authoritative=false&label=l&min_size=0&max_size=4&query=%2Blabel.mode%3Aduo"; Default → no '?'
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::event client::match_list`. The new tests should fail.
- [ ] **Step 3: Implement the Interfaces block.** `event`'s rustdoc says that 3.42 forces `external = true` (`server/api_event.go:54`).
- [ ] **Step 4: Write the live `#[ignore]` tests** in `tests/event_and_matches.rs`:

| Test | Asserts |
|---|---|
| `event_is_accepted` | With a timestamp and with `None`, both resolve to `()`. Any server answer for an empty `name` is pinned |
| `matchmaker_stats_answer` | The fields that come back are pinned, never the counts. Spec §6.6 asks for a server with no matchmaking history, but other test binaries matchmake on the same server at the same time. Record this in the task report |
| `list_matches_tells_the_kinds_apart` | One authoritative match (through the RPC) and one relayed match (through the socket). `authoritative: Some(true)` lists the first and not the second, and `Some(false)` the reverse, by id. The `label` and `query` filters, `min_size`/`max_size` and the limit range are pinned (spec §6.6) |

- [ ] **Step 5: Run the per-task checks.** Put each pinned fact in the rustdoc.
- [ ] **Step 6: Update `PARITY.md`.** Set the `Event`, `GetMatchmakerStats` and `ListMatches` rows to `done`.
- [ ] **Step 7: Commit.** Message: `feat: add event, matchmaker stats and match listing`

---

### Task 7: Docs and definition of done

**Implementer:** `general-purpose`

**Files:**
- Modify: `README.md` (only if it lists endpoint areas), `docs/follow-ups.md`

- [ ] **Step 1: Update the docs.**
  - If the README lists the supported areas, add storage, leaderboards, tournaments, RPC, events and match listing.
  - Add to `docs/follow-ups.md`, one line each in the file's style:
    - every item a task report deferred;
    - this one: "The socket's `rpc` takes `http_key: &str`, and the derived `Debug` of `api::Rpc` prints it. Consider `HttpKey` there too."

    Never add server-crash reproduction details.
- [ ] **Step 2: Run every command in `AGENTS.md` → Commands.**
  - Use the LLVM variables for coverage, and run `cargo xtask commits main`.
  - Every command should exit 0, with coverage at least 80% of lines.
  - `grep -c '| todo |' PARITY.md` should be 11.
- [ ] **Step 3: Commit.** Message: `docs: record the phase 4 data half follow-ups`
