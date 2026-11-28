# Phase 4a: friends, groups and notifications — design

- Status: approved by the maintainer on 2026-11-28.
- Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` (§2.1, §5.5, §5.8 item 4).
- Format precedent: `docs/superpowers/specs/2026-11-27-realtime-chat-parties-streams-design.md` (phase 3b, merged).
- Server facts come from `heroiclabs/nakama@v3.42.0`, the pinned protos and `proto/apigrpc.swagger.json`. Facts marked *confirm live* come from reading source, and the live tests in §6.7 must pin them.

## 1. Intent

Phase 4 brings the REST API to parity. The maintainer split it: 4a covers the social endpoints (friends, groups and notifications), and the data half (storage, leaderboards, tournaments and the rest) comes next.

Before 4a adds 22 public methods, it fixes how the crate exposes protobuf wrapper types. Today a game writes `group.open.map(|v| v.value)` to read one optional field, and `Some("Ada".to_owned().into())` to set one. Every later phase would multiply that, and nothing has been published yet, so this is the cheapest moment to change it.

## 2. Scope

### 2.1 PARITY rows (22)

| Area | Rows |
|---|---|
| Friends (7) | `AddFriends`, `BlockFriends`, `DeleteFriends`, `ImportFacebookFriends`, `ImportSteamFriends`, `ListFriends`, `ListFriendsOfFriends` |
| Groups (13) | `AddGroupUsers`, `BanGroupUsers`, `CreateGroup`, `DeleteGroup`, `DemoteGroupUsers`, `JoinGroup`, `KickGroupUsers`, `LeaveGroup`, `ListGroupUsers`, `ListGroups`, `ListUserGroups`, `PromoteGroupUsers`, `UpdateGroup` |
| Notifications (2) | `DeleteNotifications`, `ListNotifications` |

Every row ends `done`, with its Rust cell and its Test cell filled.

### 2.2 Also in 4a

- **Wrapper types become plain Rust options, crate-wide (§6.1).** This touches the generated types of every phase, including the 3a and 3b realtime types.
- **Remove the follow-up** "Settle the public ergonomics of the proto wrapper types" from `docs/follow-ups.md` when §6.1 ships.
- **Delete the orphaned doc comment** `/// Waits for the first event \`pick\` accepts.` in `crates/nakama-client/src/socket/party_tests.rs` and `party_members_tests.rs`. It was left behind when 3b moved `next_event` and now describes the wrong test.

### 2.3 Not in 4a

- **The data half of phase 4:** storage, leaderboards, tournaments, `Event`, `GetMatchmakerStats`, `ListMatches` and `RpcFunc`. The `RpcFunc` follow-up about Bearer versus `http_key` auth stays in `docs/follow-ups.md` for it.
- **Phase 4b:** purchases and subscriptions.
- **Any per-endpoint Bevy code.** The generic bridge already reaches every `Client` method (§6.8).

## 3. Goals, non-goals, anti-goals

**Goals**
- **Friends.** A game can add, block and remove friends by user id or username, list them filtered by state, list friends of friends, and import friends from Facebook and Steam.
- **Groups.** A game can:
  - create, update, delete, list and search groups;
  - join and leave a group;
  - add, kick, ban, promote and demote members;
  - list a group's members and a user's groups, each filtered by state.
- **Notifications.** A game can list stored notifications page by page and delete them.
- **Optional proto fields read and write as plain Rust options:** `Option<bool>`, `Option<String>`, `Option<i32>`, and so on, in requests, responses and realtime messages alike.
- Every method takes every field of its 3.42 proto request (parent spec §2.1). For example, `add_friends` takes `metadata`, which nakama-cpp's `addFriends` lacks.

**Non-goals:** everything in §2.3.

**Anti-goals**
- **Losing the difference between "not sent" and zero.** This is why Nakama uses wrappers (§5): an unset `name` in `UpdateGroup` means "keep the current name", an unset `open` in `ListGroups` means "any", and `state` 0 is a real value (friend, superadmin). `None` must keep meaning "not sent".
- **A wire change.** The JSON and protobuf bytes on the wire stay exactly as they are today, for REST and for both socket protocols.
- **A social token in `Debug` or logs.** The Facebook and Steam tokens passed to the import methods are credentials.
- **A path parameter sent unencoded.** Group and user ids go into URL paths through 3b's `expand_path`.

## 4. Constraints

- Every rule in `AGENTS.md` applies, and so does the 3a/3b method shape:
  - methods return `impl Future<Output = Result<T, Error>> + Send + use<>`;
  - authenticated calls go through the existing bearer helpers, so they refresh tokens and retry once after a 401.
- **Never edit `crates/nakama-client/src/generated/`.** The wrapper change goes into `xtask/src/codegen.rs`, followed by `cargo xtask codegen`.
- **`pub use pbjson_types` stays.** `Struct`, `Value` and `Timestamp` still come from it.
- **Social tokens follow phase 2's convention.** `authenticate_facebook` and `authenticate_steam` take `token: &str` and build the `api::Account*` struct inside the method. The import methods do the same and never print the token.

## 5. Approaches considered

Nakama wraps a field in `google.protobuf.BoolValue`, `StringValue`, `Int32Value` and so on when "not sent" must differ from zero or empty. Proto3 scalars cannot tell the two apart. nakama-cpp solves this with hand-written types that use `optional<T>`.

- **A. Generate wrappers as plain Rust options. The maintainer chose this.**
  - prost maps every wrapper to its primitive by default (`prost-build` `extern_paths.rs`). The crate turned that off only because pbjson needs `compile_well_known_types()` with `.google.protobuf` mapped to `::pbjson_types`.
  - Mapping just the nine wrapper paths back to primitives in both `prost_build::Config` and `pbjson_build::Builder` gives `Option<bool>`, `Option<String>` and the rest, crate-wide.
  - **A spike on 2026-11-28 confirmed it**, in a throwaway worktree that was then deleted:
    - the change took 24 lines in `codegen.rs` and 6 call sites in `src/`, each of which got shorter;
    - mechanical rewrites in the unit and live tests;
    - all 254 unit tests passed, including the codec round trips of every realtime message in both the JSON and protobuf protocols;
    - `cargo xtask itest` passed all 93 live tests and the 3 examples.
- **B. Keep the wrappers and add helpers** (an extension trait with `.value()`, typed getters). Rejected. It changes less now, but every read of an optional field keeps the `.map(|v| v.value)` noise forever, and requests still need `.into()`.
- **C. Hand-written domain types**, like nakama-cpp's `NGroup` and `NFriend`. Rejected. It reads best, but it duplicates about 100 types over the remaining phases, and they drift from the protos.

## 6. Design (decided)

### 6.1 Wrapper types in codegen

`xtask/src/codegen.rs` maps these paths before `compile_well_known_types()` and `.extern_path(".google.protobuf", "::pbjson_types")`, in both builders:

| Proto type | Rust type |
|---|---|
| `.google.protobuf.BoolValue` | `bool` |
| `.google.protobuf.BytesValue` | `::prost::alloc::vec::Vec<u8>` |
| `.google.protobuf.DoubleValue` | `f64` |
| `.google.protobuf.FloatValue` | `f32` |
| `.google.protobuf.Int32Value` | `i32` |
| `.google.protobuf.Int64Value` | `i64` |
| `.google.protobuf.StringValue` | `::prost::alloc::string::String` |
| `.google.protobuf.UInt32Value` | `u32` |
| `.google.protobuf.UInt64Value` | `u64` |

prost keeps each field `#[prost(message, optional)]` and encodes it through prost's own `Message` impls for the primitives. That is the wrapper's binary form, so the protobuf wire is unchanged. pbjson serialises a `Some` value as the bare JSON value, which is exactly the proto3 JSON form of a 32-bit, bool, float or string wrapper.

**64-bit wrappers.** Proto3 JSON writes `Int64Value` and `UInt64Value` as strings, while serde writes and reads `i64` as a number. In 3.42 the only 64-bit wrappers are the `expiry` fields of four leaderboard and tournament list requests. Those travel as query parameters, so no JSON body or response carries one. Add a codegen comment that says so. A later proto bump that puts a 64-bit wrapper into a body or a response needs a serde override and a test.

**Fallout to fix in the same task:**
- the 6 call sites that build wrappers by hand: `link/mod.rs` (`sync`), `socket/chat.rs` (`persistence`, `hidden`), `socket/social.rs` (`status`), and `socket/matches.rs` and `socket/party_members.rs` (`count_multiple`);
- the tests that build or read wrappers;
- the `update_account` rustdoc example, which becomes `Some("Ada".into())`;
- any rustdoc that mentions `BoolValue`, `StringValue` or `Int32Value`.

### 6.2 Method shape

These rules extend the existing REST methods (`get_users`, `list_channel_messages`, `list_parties`, `update_account`):

- **Query and path parameters are plain arguments:**
  - a repeated field becomes a slice (`&[&str]`), and an empty slice sends no key, as in `get_users`;
  - an optional field becomes `Option<T>`, and `None` sends no key;
  - a path id becomes `&str`, encoded by `expand_path`.
- **A JSON body with several optional fields takes the generated request struct,** as `update_account` does. This applies to `create_group` and `update_group`.
- **Endpoints that return `google.protobuf.Empty` resolve to `()`.**
- **State filters take the typed enum, never a raw `i32`:**
  - `list_friends` takes `Option<api::friend::State>`;
  - `list_group_users` takes `Option<api::group_user_list::group_user::State>`;
  - `list_user_groups` takes `Option<api::user_group_list::user_group::State>`.

  The method sends the enum's number.
- **Reading a state.** Responses carry `state` as the proto's `Option<i32>`. A hand-written `state()` method on `api::Friend`, `api::group_user_list::GroupUser` and `api::user_group_list::UserGroup` returns `Option<State>`, which is `None` when the field is absent or holds an unknown value. It mirrors prost's own getters for enum-typed fields.

### 6.3 Friends (`client/friend.rs`)

| Method | Route | Returns |
|---|---|---|
| `add_friends(session, ids: &[&str], usernames: &[&str], metadata: Option<&str>)` | `POST /v2/friend` | `()` |
| `block_friends(session, ids, usernames)` | `POST /v2/friend/block` | `()` |
| `delete_friends(session, ids, usernames)` | `DELETE /v2/friend` | `()` |
| `list_friends(session, limit: Option<i32>, state: Option<friend::State>, cursor: Option<&str>)` | `GET /v2/friend` | `api::FriendList` |
| `list_friends_of_friends(session, limit: Option<i32>, cursor: Option<&str>)` | `GET /v2/friend/friends` | `api::FriendsOfFriendsList` |
| `import_facebook_friends(session, token: &str, vars: HashMap<String, String>, reset: Option<bool>)` | `POST /v2/friend/facebook` | `()` |
| `import_steam_friends(session, token: &str, vars: HashMap<String, String>, reset: Option<bool>)` | `POST /v2/friend/steam` | `()` |

The two imports send `api::AccountFacebook` or `api::AccountSteam` as the body and `reset` as a query parameter. Each rustdoc states:
- what `reset` does (it replaces the imported friends instead of adding to them, *confirm live*);
- that the server must be configured for that provider.

### 6.4 Groups (`client/group.rs`)

| Method | Route | Returns |
|---|---|---|
| `create_group(session, group: api::CreateGroupRequest)` | `POST /v2/group` | `api::Group` |
| `update_group(session, update: api::UpdateGroupRequest)` | `PUT /v2/group/{groupId}`, with the path id taken from `update.group_id` | `()` |
| `delete_group(session, group_id: &str)` | `DELETE /v2/group/{groupId}` | `()` |
| `join_group(session, group_id)` / `leave_group(session, group_id)` | `POST /v2/group/{groupId}/join` / `…/leave` | `()` |
| `add_group_users`, `kick_group_users`, `ban_group_users`, `promote_group_users`, `demote_group_users` (each takes `session, group_id: &str, user_ids: &[&str]`) | `POST /v2/group/{groupId}/{add,kick,ban,promote,demote}` | `()` |
| `list_groups(session, name: Option<&str>, lang_tag: Option<&str>, members: Option<i32>, open: Option<bool>, limit: Option<i32>, cursor: Option<&str>)` | `GET /v2/group` | `api::GroupList` |
| `list_group_users(session, group_id, limit: Option<i32>, state: Option<GroupUser State>, cursor: Option<&str>)` | `GET /v2/group/{groupId}/user` | `api::GroupUserList` |
| `list_user_groups(session, user_id, limit: Option<i32>, state: Option<UserGroup State>, cursor: Option<&str>)` | `GET /v2/user/{userId}/group` | `api::UserGroupList` |

*Design call:* `update_group` sends the whole struct as the JSON body, including `group_id`, even though the swagger body type (`NakamaUpdateGroupBody`) omits that field and the gateway takes the id from the path. If the live test shows the server rejects a body `groupId`, send the body without it.

The five member methods share one private helper. `list_groups` has 7 arguments, so it may need `#[allow(clippy::too_many_arguments)]`, as `add_matchmaker_party` does, because the full-proto-fields rule forces the count. The rustdoc pins the server's filter rules, such as which filters combine with `name` and what a `%` in `name` means (*confirm live*).

### 6.5 Notifications (`client/notification.rs`)

| Method | Route | Returns |
|---|---|---|
| `list_notifications(session, limit: Option<i32>, cacheable_cursor: Option<&str>)` | `GET /v2/notification` | `api::NotificationList` |
| `delete_notifications(session, ids: &[&str])` | `DELETE /v2/notification` | `()` |

The rustdoc explains `cacheable_cursor`: the list returns one, and the next call passes it back to get only newer notifications (*confirm live*). Realtime notifications already arrive as `RealtimeEvent::Notifications` (3a). This REST pair reads and clears the stored ones.

### 6.6 Errors and live facts

There is no new error type. Server rejections surface as `Error::Api` with the server's status and message, as in every other method. Each new method's rustdoc carries the server behaviour a game would trip over, pinned by a live test. Examples:
- what adding an existing friend or a blocked user does;
- who may update, delete or kick: superadmin and admin rules;
- what happens on a full group (`max_count`) and on a closed group, where joining becomes a join request.

### 6.7 Tests

- **Unit tests** per method use `FakeHttpTransport`. They assert:
  - the HTTP method and the encoded path;
  - the exact query keys: repeated keys for slices, no key for `None` or an empty slice;
  - the JSON body;
  - the bearer header.
- **The codegen change keeps 3a/3b's codec round-trip tests green unchanged in meaning,** in both protocols. One new unit test pins that a `Some(false)`/`Some(0)`/`Some("")` wrapper is sent, while `None` is omitted.
- **Live tests run against the Docker Nakama 3.42 server,** one file per area: `tests/friends.rs`, `tests/groups.rs` and `tests/notifications.rs`.
  - Each test uses fresh device accounts and unique names, so the binaries stay safe to run in parallel.
  - **Friends:** cover the full invite → accept → list-by-state → block → delete cycle between two users, and friends of friends with three users.
  - **Imports:** the test server has no Facebook or Steam configuration, so pin the rejection with a fake token, as `tests/auth.rs` does for authentication.
  - **Groups:**
    - create → update → list with each filter → join an open group;
    - join a closed group, which creates a join request that an admin then accepts with `add_group_users`;
    - promote, demote, kick and ban;
    - leave and delete;
    - the permission errors.
  - **Notifications:** create them through server-side behaviour. A friend request should give the target a persistent notification (*confirm live*). If it does not, add a `clientrpc.send_notification` RPC to `tests/server/main.go`.
- **3b's `clientrpc.create_group` test RPC may stay.** Switching `tests/realtime_chat.rs` to the new `create_group` is optional.

### 6.8 Bevy

There is no per-endpoint code. Bevy games reach the 22 methods through the existing generic bridge. The wrapper change reaches Bevy users only through the re-exported `nakama_client` types. Check that `bevy_nakama` and its examples and tests compile and pass, and update any doc that mentions the old wrapper types.

### 6.9 Docs and tracking

- **`PARITY.md`:** 22 rows become `done`.
- **`docs/follow-ups.md`:** remove the wrapper-ergonomics item when it ships, and add any new deferred item.
- **README:** if its API overview lists endpoint areas, add friends, groups and notifications.

## 7. Left to the builder

- **File layout and helper names**, such as the shared group-member helper and where the `state()` impls live, as long as files stay under the size rules.
- **Short public aliases for the three `State` enums**, such as `api::GroupUserState`, if the long paths hurt the docs. Add them consistently or not at all.
- **Whether `update_group` checks for an empty `group_id` before sending,** or lets the server reject the request.
- **Task order inside the plan,** except that the codegen change comes first, because every later task builds on the new types.
