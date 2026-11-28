# Phase 4a: Friends, Groups and Notifications Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring the 22 social REST endpoints (friends, groups, notifications) to Nakama 3.42 parity. First, change codegen so every protobuf wrapper type becomes a plain Rust option, crate-wide.

**Architecture:**
- **Codegen.** `xtask/src/codegen.rs` maps the nine `google.protobuf.*Value` wrappers to primitives in both prost and pbjson. The generated types then carry `Option<bool>`, `Option<String>`, `Option<i32>` and so on. The wire bytes do not change.
- **Endpoints.** The 22 endpoints become `Client` methods in three new modules: `client/friend.rs`, `client/group.rs` and `client/group_members.rs`, and `client/notification.rs`. They use the existing request pipeline: `bearer_call`, `bearer_call_at`, `expand_path` and `credential_call_unit`.
- **Bevy.** Nothing changes. Bevy reaches every `Client` method through the generic bridge.

**Tech Stack:**
- Rust 2024 and tokio;
- prost 0.14 and pbjson 0.9, both generated;
- the Docker Nakama 3.42 test server.

**Spec:** `docs/superpowers/specs/2026-11-28-social-friends-groups-notifications-design.md`. Its parent is `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`.

## Global Constraints

- **Crate boundaries.** `nakama-client` must not depend on Bevy, and `bevy_nakama` has no per-endpoint code.
- **Versions.** `edition = "2024"`, `rust-version = "1.97.1"`, Bevy `0.20` with `default-features = false`, Nakama server `3.42.0`.
- **TLS.** rustls `0.23` with `ring` and `webpki-roots`. `aws-lc-rs` and `aws-lc-sys` are banned, and `cargo deny check` stays green.
- **Secrets.** Tokens never appear in `Debug` output, logs or error text. The Facebook and Steam tokens of the two import methods are passed as `token: &str` and placed straight into the body. They are never stored, logged or formatted.
- **Proto fields.** Every method takes every field of its 3.42 proto request.
- **Wire.** The JSON and protobuf bytes stay exactly as they are today, for REST and for both socket protocols (spec §3).
- **Futures.** Every `Client` method returns `impl Future<Output = Result<T, Error>> + Send + use<>`. It clones the session and builds its query or path before the `async move`, as `client/chat.rs` does.
- **Method shape** (spec §6.2):
  - a query or path parameter is a plain argument;
  - a repeated field is a `&[&str]`, and an empty slice sends no key;
  - an optional field is an `Option<T>`, and `None` sends no key;
  - a path id is a `&str`, encoded by `expand_path`;
  - `create_group` and `update_group` take the generated request struct;
  - a `google.protobuf.Empty` reply resolves to `()`;
  - a state filter takes the typed enum and sends its number;
  - query keys use proto field names (`lang_tag`, `user_ids`, `cacheable_cursor`), as `get_users` does with `facebook_ids`. They are sent in the order of the method's parameters.
- **Auth path.** Every new method uses the bearer helpers, which refresh a token that is about to expire and resend once after a 401. The exception is `import_facebook_friends` and `import_steam_friends`. They verify a third-party credential, so they use `credential_call_unit`, as the link methods do: a 401 is returned as is.
- **Rustdoc.**
  - Every method names its nakama-cpp counterpart from `PARITY.md`'s nakama-cpp column, or says nakama-cpp has none.
  - Every server rule a live test pins goes in the rustdoc of the method it concerns. That includes every fact the spec marks *confirm live*.
- **Code shape.**
  - Files stay at 200-400 lines (800 max), and functions under 50 lines.
  - No `unsafe`.
  - The test comes first.
  - Coverage stays at least 80% of lines, excluding `src/generated/` and `xtask/`.
- **Generated code.** Never edit `crates/nakama-client/src/generated/`. Change `xtask/src/codegen.rs`, then run `cargo xtask codegen`.
- **Live tests.**
  - Every test uses fresh device accounts (`common::device_session`) and unique names (`common::unique`), so the test binaries stay safe to run in parallel.
  - Errors are pinned with `common::assert_api_error_message`: exact status, gRPC code and message.
  - Never loosen an assertion to make it pass. Where the server contradicts the spec, the live behaviour wins: record it in the rustdoc and in the task report.
- **Checks.**
  - Every task runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` and `cargo xtask parity`.
  - Tasks 1, 2, 5 and 6 also run `cargo xtask itest`.
  - Task 7 runs every command in `AGENTS.md` → Commands. Coverage needs `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata`.

## Review Focus

1. **A group name with a space and a non-ASCII character,** such as `Clã dos Ventos`. `create_group` stores it unchanged, and `list_groups` with `name` set to the full name finds the group, so the query encoding survives the gateway (Task 5).
2. **`update_group` with one field set.** After setting only `description`, the other fields keep their values. `open: Some(false)` closes a group, which shows that `Some(false)` is sent and not dropped as a default (Task 5).
3. **Empty slices.** `add_friends(&session, &[], &[], None)` and `add_group_users(&session, id, &[])` send no id key. The live test pins the server's answer, so the rustdoc can state it (Tasks 2 and 5).
4. **Paging with `limit: Some(1)`.** Following `cursor` through `list_friends` visits every friend exactly once, and the last page has an empty cursor (Task 2).
5. **A malformed group id,** such as `not-a-uuid`, in `join_group`. It returns the server's `Error::Api` (pinned), not a panic or `Error::Internal` (Task 5).

---

## File structure

| File | Responsibility |
|---|---|
| `xtask/src/codegen.rs` | wrapper-to-primitive mapping in both builders |
| `crates/nakama-client/src/generated/*` | regenerated, never hand-edited |
| `crates/nakama-client/src/client/friend.rs` | the 7 friend methods and `api::Friend::state` |
| `crates/nakama-client/src/client/group.rs` | create, update, delete, list, join and leave |
| `crates/nakama-client/src/client/group_members.rs` | add, kick, ban, promote and demote; `list_group_users`; `list_user_groups`; the two group `state()` methods |
| `crates/nakama-client/src/client/notification.rs` | `list_notifications`, `delete_notifications` |
| `crates/nakama-client/src/client/mod.rs` | `mod` lines |
| `crates/nakama-client/tests/friends.rs`, `groups.rs`, `notifications.rs` | live `#[ignore]` tests |
| `PARITY.md`, `docs/follow-ups.md`, `README.md` | tracking and docs |

---

### Task 1: Wrapper types as plain Rust options

**Implementer:** `nakama-porter`. It also follows `bevy-nakama-integration` if a `bevy_nakama` file needs a change.

**Files:**
- Modify:
  - `xtask/src/codegen.rs`;
  - regenerated `crates/nakama-client/src/generated/`;
  - `crates/nakama-client/src/client/link/mod.rs`;
  - in `crates/nakama-client/src/socket/`: `chat.rs`, `social.rs`, `matches.rs` and `party_members.rs`;
  - `crates/nakama-client/src/client/account.rs` (the `update_account` rustdoc example);
  - `crates/nakama-client/src/api.rs` (tests);
  - in `src/socket/`: `codec_tests.rs`, `chat_tests.rs`, `social_tests.rs`, `matches_tests.rs`, `party_tests.rs` and `party_members_tests.rs`;
  - `crates/nakama-client/tests/realtime_chat.rs`, `tests/realtime_social.rs`;
  - `docs/follow-ups.md`.
- A spike diff is kept for reference only, outside the repository: `/tmp/claude-1000/-home-gustavo-Projetos-nakama-bevy/a9ea078d-b929-48e0-ab85-e5c33899c6a7/scratchpad/spike-wrappers.diff`.

**Interfaces:**
- Produces: every generated field typed `Option<::pbjson_types::{Bool,Bytes,Double,Float,Int32,Int64,String,UInt32,UInt64}Value>` becomes `Option<bool>`, `Option<Vec<u8>>`, `Option<f64>`, `Option<f32>`, `Option<i32>`, `Option<i64>`, `Option<String>`, `Option<u32>` or `Option<u64>`. Examples:
  - `api::Group::open: Option<bool>`;
  - `api::UpdateGroupRequest::name: Option<String>`;
  - `api::Friend::state: Option<i32>`;
  - `realtime::ChannelJoin::persistence: Option<bool>`.
- `pbjson_types` stays re-exported, because of `Struct`, `Value` and `Timestamp`.

- [ ] **Step 1: Write the failing tests.**

```rust
// crates/nakama-client/src/api.rs, mod tests
#[test] fn wrappers_are_plain_options_and_keep_presence()
// UpdateGroupRequest { group_id: "g", name: Some(String::new()), open: Some(false), ..Default::default() }
//   serialises to exactly json!({"group_id":"g","name":"","open":false})
// Group from {"id":"g","open":false} → open == Some(false); from {"id":"g"} → open == None
// Friend from {"state":0} → state == Some(0); from {} → state == None

// crates/nakama-client/src/socket/codec_tests.rs
#[test] fn wrapper_presence_survives_both_protocols()
// ChannelJoin { target: "t", persistence: Some(false), hidden: None, .. }:
//   the JSON text contains "persistence":false and no "hidden" key;
//   decode(encode(..)) == the original for Protocol::Json and Protocol::Protobuf
```

- [ ] **Step 2: Run** `cargo test -p nakama-client --lib`. It should fail to compile, because the fields are still wrappers.
- [ ] **Step 3: Implement spec §6.1.**
  - Add the nine `(proto path, Rust type)` pairs from the spec §6.1 table. Apply each with `extern_path` on both `prost_build::Config` and `pbjson_build::Builder`, before the existing `.extern_path(".google.protobuf", "::pbjson_types")`.
  - Add the codegen comment on 64-bit wrappers that the spec §6.1 paragraph gives.
  - Run `cargo xtask codegen`.
  - Fix the 6 call sites spec §6.1 lists. Each one becomes a direct field, for example `persistence,` or `status: status.map(str::to_owned)`.
- [ ] **Step 4: Fix the remaining fallout.**
  - Rewrite the tests that build or read wrappers.
  - Change the `update_account` example to `Some("Ada".into())`.
  - `grep -rn "BoolValue\|StringValue\|Int32Value" crates/ README.md docs/` outside `src/generated/` must find no stale doc mention.
  - Delete the orphaned `/// Waits for the first event \`pick\` accepts.` line in `party_tests.rs` and in `party_members_tests.rs`.
  - Remove the follow-up "Settle the public ergonomics of the proto wrapper types…" from `docs/follow-ups.md`.
- [ ] **Step 5: Run the per-task checks and `cargo xtask itest`.** Everything should pass, including all live tests and the 3 examples. This proves the wire did not change.
- [ ] **Step 6: Commit.** Message: `refactor: generate protobuf wrapper types as plain Rust options`

---

### Task 2: Friends

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/friend.rs`, `crates/nakama-client/tests/friends.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes:
  - Task 1's types;
  - `routes::{ADD_FRIENDS, BLOCK_FRIENDS, DELETE_FRIENDS, LIST_FRIENDS, LIST_FRIENDS_OF_FRIENDS, IMPORT_FACEBOOK_FRIENDS, IMPORT_STEAM_FRIENDS}`;
  - `refresh::{bearer_call, bearer_call_unit, credential_call_unit}`.
- Produces (all on `Client`, all with `session: &Session` first):
  - `add_friends(ids: &[&str], usernames: &[&str], metadata: Option<&str>) -> ()`: `POST /v2/friend`, query `ids`, `usernames`, `metadata`;
  - `block_friends(ids: &[&str], usernames: &[&str]) -> ()`: `POST /v2/friend/block`;
  - `delete_friends(ids: &[&str], usernames: &[&str]) -> ()`: `DELETE /v2/friend`;
  - `list_friends(limit: Option<i32>, state: Option<api::friend::State>, cursor: Option<&str>) -> api::FriendList`: `GET /v2/friend`, query `limit`, `state` (as its number), `cursor`;
  - `list_friends_of_friends(limit: Option<i32>, cursor: Option<&str>) -> api::FriendsOfFriendsList`: `GET /v2/friend/friends`;
  - `import_facebook_friends(token: &str, vars: HashMap<String, String>, reset: Option<bool>) -> ()`: `POST /v2/friend/facebook`, body `api::AccountFacebook { token, vars }`, query `reset`, through `credential_call_unit`;
  - `import_steam_friends(token: &str, vars: HashMap<String, String>, reset: Option<bool>) -> ()`: `POST /v2/friend/steam`, body `api::AccountSteam { token, vars }`, query `reset`, through `credential_call_unit`;
  - `impl api::Friend { pub fn state(&self) -> Option<api::friend::State> }`. It returns `None` when the field is absent or holds an unknown number.

- [ ] **Step 1: Write the failing unit tests** in `client/friend.rs`, using `FakeHttpTransport` and the `client::fixtures` helpers:

```rust
#[tokio::test] async fn add_friends_sends_repeated_keys_and_metadata() // POST, Bearer, url ends "/v2/friend?ids=a&ids=b&usernames=c&metadata=%7B%22k%22%3A1%7D" for (&["a","b"], &["c"], Some(r#"{"k":1}"#))
#[tokio::test] async fn friend_calls_send_no_key_for_empty_input()   // add_friends(&[], &[], None), block_friends(&[], &[]), delete_friends(&[], &[]): no '?' in the url; methods POST, POST, DELETE; paths /v2/friend, /v2/friend/block, /v2/friend
#[tokio::test] async fn list_friends_sends_state_number()            // url ends "/v2/friend?limit=10&state=1&cursor=c1" for (Some(10), Some(friend::State::InviteSent), Some("c1")); body {"friends":[{"user":{"id":"u2"},"state":2}],"cursor":"n"} → friends[0].state() == Some(friend::State::InviteReceived)
#[tokio::test] async fn list_friends_of_friends_sends_query()        // GET, url ends "/v2/friend/friends?limit=5&cursor=c"
#[tokio::test] async fn imports_send_token_in_body_and_reset_in_query() // facebook: POST url ends "/v2/friend/facebook?reset=true", json_body == {"token":"fb-token","vars":{"k":"v"}}; steam: same on "/v2/friend/steam?reset=false"
#[tokio::test] async fn import_returns_401_without_refresh_or_resend() // fake answers 401 once: Err(Error::Api{status:401,..}) and exactly one request was sent
#[test] fn friend_state_is_none_for_absent_or_unknown()             // Friend{state:None}.state()==None; Some(9)→None; Some(3)→Some(State::Blocked)
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::friend`. The new tests should fail.
- [ ] **Step 3: Implement the Interfaces block.**
  - The rustdoc carries the facts pinned in Step 5.
  - The test server cannot exercise a real import, so each import's rustdoc takes two facts from the 3.42 server source and says so: what `reset` does, and that the server must be configured for that provider.
- [ ] **Step 4: Write the live `#[ignore]` tests** in `tests/friends.rs`. A, B and C are fresh device users.

| Test | Asserts |
|---|---|
| `invite_accept_and_states` | A `add_friends([B.id])`. A's `list_friends` shows B with `state() == InviteSent`, and B's shows A as `InviteReceived`. B `add_friends(usernames: [A.username])`, and then both show `Friend` |
| `list_friends_filters_by_state` | After A invites B and C accepts A, `list_friends(state: Some(Friend))` holds only C, and `Some(InviteSent)` holds only B |
| `paging_visits_every_friend_once` | Review Focus 4. A has 3 friends. `limit: Some(1)` with the cursor followed returns 3 distinct ids, and the last cursor is empty |
| `block_then_delete` | A `block_friends([B.id])`, and A's list shows B as `Blocked`. B's view of A is pinned to the live result. Then A `delete_friends([B.id])`, and B is gone from A's list |
| `add_friends_with_metadata` | `metadata: Some(r#"{"source":"test"}"#)` is accepted. Where the server stores it is pinned live |
| `empty_input_is_pinned` | Review Focus 3: `add_friends(&[], &[], None)` returns the server's exact answer, pinned |
| `friends_of_friends_lists_second_degree` | A–B and B–C are friends, and A's `list_friends_of_friends` has an entry for C referred by B. The exact shape is pinned live |
| `imports_are_rejected_without_provider_config` | Fake Facebook and Steam tokens give the server's exact error, pinned. If it is a 401, use `assert_credential_rejected`, so the session was not refreshed |

- [ ] **Step 5: Run the per-task checks and `cargo xtask itest`.** Every test should pass. Put each pinned server fact in the matching method's rustdoc.
- [ ] **Step 6: Update `PARITY.md`.** Set the 7 friend rows to `done`. The Rust cell names the method, and the Test cell names its live test. Run `cargo xtask parity`. It should pass.
- [ ] **Step 7: Commit.** Message: `feat: add the friend endpoints`

---

### Task 3: Group lifecycle

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/group.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`

**Interfaces:**
- Consumes: Task 1's types, `routes::{CREATE_GROUP, UPDATE_GROUP, DELETE_GROUP, LIST_GROUPS, JOIN_GROUP, LEAVE_GROUP}`, `request::expand_path` and `refresh::{bearer_call, bearer_call_unit, bearer_call_at}`.
- Produces (on `Client`, `session: &Session` first):
  - `create_group(group: api::CreateGroupRequest) -> api::Group`: `POST /v2/group` with the struct as the body;
  - `update_group(update: api::UpdateGroupRequest) -> ()`: `PUT /v2/group/{groupId}`, with the path from `update.group_id` and the whole struct as the body (spec §6.4 design call);
  - `delete_group(group_id: &str) -> ()`: `DELETE /v2/group/{groupId}`;
  - `join_group(group_id: &str) -> ()` and `leave_group(group_id: &str) -> ()`: `POST /v2/group/{groupId}/join` and `/leave`;
  - `list_groups(name: Option<&str>, lang_tag: Option<&str>, members: Option<i32>, open: Option<bool>, limit: Option<i32>, cursor: Option<&str>) -> api::GroupList`: `GET /v2/group`, query in that order. It may carry `#[allow(clippy::too_many_arguments)]`.

- [ ] **Step 1: Write the failing unit tests** in `client/group.rs`:

```rust
#[tokio::test] async fn create_group_sends_the_struct()        // POST "/v2/group", json_body == {"name":"Clã dos Ventos","open":true,"max_count":10}; reply {"id":"g1","name":"Clã dos Ventos","open":true} → group.id == "g1", group.open == Some(true)
#[tokio::test] async fn update_group_puts_to_the_encoded_id()  // PUT, url ends "/v2/group/g%201" for group_id "g 1"; json_body == {"group_id":"g 1","description":"d","open":false}
#[tokio::test] async fn delete_join_leave_use_their_paths()     // DELETE "/v2/group/g1", POST "/v2/group/g1/join", POST "/v2/group/g1/leave"; no body, Bearer
#[tokio::test] async fn list_groups_sends_every_filter()       // url ends "/v2/group?name=Cl%C3%A3%25&lang_tag=pt&members=5&open=false&limit=10&cursor=c1"
#[tokio::test] async fn list_groups_sends_no_query_for_none()  // no '?' in the url
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::group`. The new tests should fail.
- [ ] **Step 3: Implement** the Interfaces block. Server rules are added to the rustdoc in Task 5.
- [ ] **Step 4: Run** the per-task checks. They should pass.
- [ ] **Step 5: Commit.** Message: `feat: add the group lifecycle endpoints`

---

### Task 4: Group members

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/group_members.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`

**Interfaces:**
- Consumes: `routes::{ADD_GROUP_USERS, KICK_GROUP_USERS, BAN_GROUP_USERS, PROMOTE_GROUP_USERS, DEMOTE_GROUP_USERS, LIST_GROUP_USERS, LIST_USER_GROUPS}` and the Task 3 helpers.
- Produces (on `Client`, `session: &Session` first):
  - `add_group_users`, `kick_group_users`, `ban_group_users`, `promote_group_users` and `demote_group_users`, each taking `(group_id: &str, user_ids: &[&str]) -> ()`. Each is `POST /v2/group/{groupId}/{add|kick|ban|promote|demote}` with query `user_ids`, and all five go through one private helper that takes the route;
  - `list_group_users(group_id: &str, limit: Option<i32>, state: Option<api::group_user_list::group_user::State>, cursor: Option<&str>) -> api::GroupUserList`: `GET /v2/group/{groupId}/user`;
  - `list_user_groups(user_id: &str, limit: Option<i32>, state: Option<api::user_group_list::user_group::State>, cursor: Option<&str>) -> api::UserGroupList`: `GET /v2/user/{userId}/group`;
  - `impl api::group_user_list::GroupUser { pub fn state(&self) -> Option<group_user::State> }` and `impl api::user_group_list::UserGroup { pub fn state(&self) -> Option<user_group::State> }`, with the same rule as `Friend::state`.

- [ ] **Step 1: Write the failing unit tests** in `client/group_members.rs`:

```rust
#[tokio::test] async fn member_actions_use_their_routes()      // for each of add/kick/ban/promote/demote with ("g1", &["u1","u2"]): POST, url ends "/v2/group/g1/<action>?user_ids=u1&user_ids=u2"
#[tokio::test] async fn member_action_with_no_users_sends_no_key() // add_group_users("g1", &[]): url ends "/v2/group/g1/add"
#[tokio::test] async fn list_group_users_sends_state_number()  // url ends "/v2/group/g1/user?limit=20&state=3&cursor=c" for State::JoinRequest; reply {"group_users":[{"user":{"id":"u"},"state":1}]} → group_users[0].state() == Some(State::Admin)
#[tokio::test] async fn list_user_groups_encodes_the_user_id() // url ends "/v2/user/u%2F1/group?state=2" for ("u/1", None, Some(State::Member), None)
#[test] fn group_states_are_none_for_absent_or_unknown()      // both state() methods: None → None, Some(7) → None, Some(0) → Some(Superadmin)
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::group_members`. The new tests should fail.
- [ ] **Step 3: Implement** the Interfaces block.
- [ ] **Step 4: Run** the per-task checks. They should pass.
- [ ] **Step 5: Commit.** Message: `feat: add the group member endpoints`

---

### Task 5: Live group tests

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/tests/groups.rs`
- Modify: the rustdoc in `client/group.rs` and `client/group_members.rs`, and `PARITY.md`

**Interfaces:**
- Consumes: Tasks 3-4 and `common::{client, device_session, unique, assert_api_error_message}`.

- [ ] **Step 1: Write the live `#[ignore]` tests.** S (the creator, superadmin), M and N are fresh device users. Group names are `unique("…")`, and the Review Focus 1 test appends its fixed text to the unique prefix.

| Test | Asserts |
|---|---|
| `create_returns_the_group_and_creator_is_superadmin` | `create_group` with name, description, lang_tag `pt`, `open: true` and `max_count: 10` returns those values and `edge_count == 1`. `list_group_users` shows S with `state() == Superadmin` |
| `non_ascii_name_round_trips_and_is_found` | Review Focus 1: the name ends `Clã dos Ventos`. `list_groups(name: Some(full name))` returns the group |
| `update_one_field_keeps_the_rest` | Review Focus 2. Updating only `description` leaves the name and `lang_tag` unchanged in `list_groups`. Then `open: Some(false)` makes the group closed |
| `list_groups_filters` | Each of `lang_tag`, `members` and `open` narrows the result as the server defines. Combining a filter with `name`, and a `%` in `name`, are each pinned live |
| `open_group_join_and_leave` | M `join_group` gives M `Member` in `list_group_users` and in M's `list_user_groups`. After M `leave_group`, M is gone |
| `closed_group_join_is_a_request_accepted_by_add` | M's join on a closed group gives M `JoinRequest`. S `add_group_users([M])` makes M `Member` |
| `promote_and_demote_move_one_step` | M goes from `Member` to `Admin` with promote, then back with demote. The result of promoting an admin is pinned live |
| `kick_and_ban` | A kick removes N. A ban removes M, and M's next `join_group` returns the pinned error |
| `permissions_are_enforced` | M (a member) calling `update_group`, `kick_group_users` and `delete_group` each gets the pinned error |
| `full_group_rejects_join` | With `max_count: 1`, M's join returns the pinned error |
| `delete_group_removes_it` | After S `delete_group`, `list_groups(name)` no longer finds it and `join_group` gets the pinned error |
| `empty_user_ids_is_pinned` | Review Focus 3: `add_group_users(id, &[])` gives the server's exact answer |
| `malformed_group_id_is_an_api_error` | Review Focus 5: `join_group("not-a-uuid")` gives the pinned `Error::Api` |

- [ ] **Step 2: Run the per-task checks and `cargo xtask itest`.** Every test should pass. Put each pinned fact in the matching rustdoc: who may update, delete, kick, ban, promote and demote; the join request; the full group; the `list_groups` filter rules; the accepted `limit` range.
- [ ] **Step 3: Update `PARITY.md`.** Set the 13 group rows to `done`, each with its method and live test. Run `cargo xtask parity`. It should pass.
- [ ] **Step 4: Commit.** Message: `test: add live group tests and pin the server rules`

---

### Task 6: Notifications

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/notification.rs`, `crates/nakama-client/tests/notifications.rs`
- Modify: `crates/nakama-client/src/client/mod.rs` and `PARITY.md`, plus `tests/server/main.go` only if Step 4 needs it

**Interfaces:**
- Consumes: `routes::{LIST_NOTIFICATIONS, DELETE_NOTIFICATIONS}` and Task 2's `add_friends`.
- Produces (on `Client`, `session: &Session` first):
  - `list_notifications(limit: Option<i32>, cacheable_cursor: Option<&str>) -> api::NotificationList`: `GET /v2/notification`;
  - `delete_notifications(ids: &[&str]) -> ()`: `DELETE /v2/notification`, query `ids`.

- [ ] **Step 1: Write the failing unit tests** in `client/notification.rs`:

```rust
#[tokio::test] async fn list_notifications_sends_query()       // GET, url ends "/v2/notification?limit=10&cacheable_cursor=cc"; reply {"notifications":[{"id":"n1","code":-2,"persistent":true}],"cacheable_cursor":"next"} → decoded
#[tokio::test] async fn delete_notifications_sends_ids()       // DELETE, url ends "/v2/notification?ids=n1&ids=n2"; &[] sends no '?'
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::notification`. The new tests should fail. Then implement the Interfaces block.
- [ ] **Step 3: Write the live `#[ignore]` tests.**

| Test | Asserts |
|---|---|
| `friend_request_leaves_a_stored_notification` | A `add_friends([B.id])`. B's `list_notifications(Some(10), None)` holds a persistent notification from A with the pinned code (`-2` in server source) |
| `delete_removes_it` | B deletes that id, and the next list no longer has it |
| `cacheable_cursor_returns_only_newer` | After listing, C also invites B. Listing again with the returned `cacheable_cursor` holds only C's notification |

- [ ] **Step 4: If no notification arrives from a friend request on 3.42,** add `clientrpc.send_notification` (target user id, subject, code 100, persistent) to `tests/server/main.go` and use it instead. Record the finding in the rustdoc and the report.
- [ ] **Step 5: Run the per-task checks and `cargo xtask itest`.** They should pass. Put the `cacheable_cursor` rule in the rustdoc.
- [ ] **Step 6: Update `PARITY.md`.** Set the 2 rows to `done`, then run `cargo xtask parity`.
- [ ] **Step 7: Commit.** Message: `feat: add the notification endpoints`

---

### Task 7: Docs and definition of done

**Implementer:** `general-purpose`

**Files:**
- Modify: `README.md` (only if it lists endpoint areas), `docs/follow-ups.md`

- [ ] **Step 1: Update the docs.**
  - If the README lists the supported areas, add friends, groups and notifications.
  - Add to `docs/follow-ups.md` every item a task report deferred, one line each in the file's style. Never add server-crash reproduction details.
- [ ] **Step 2: Run every command in `AGENTS.md` → Commands.** Use the LLVM variables for coverage and `cargo xtask commits main`. Every command should exit 0, with coverage at least 80% of lines. `grep -c '| todo |' PARITY.md` should be 29.
- [ ] **Step 3: Commit.** Message: `docs: record the phase 4a follow-ups`
