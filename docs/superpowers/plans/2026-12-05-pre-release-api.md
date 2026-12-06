# Pre-0.1.0 public API decisions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Settle the public API before the first crates.io release: `#[non_exhaustive]` on five types, and a crate-owned `GroupMemberState` (with `Banned`) for the group list filters and their response accessors.

**Architecture:** Two code tasks in `crates/nakama-client`, one per decision, each with its own tests and its own `docs/follow-ups.md` lines. A third task records the "no change" and "deferred" decisions in `docs/follow-ups.md`. `bevy_nakama` and the generated code do not change.

**Tech Stack:** Rust 2024, prost/pbjson generated types, tokio tests, `FakeHttpTransport` unit tests, live tests against the Docker Nakama 3.42 test server (`cargo xtask itest`).

**Spec:** `docs/superpowers/specs/2026-12-05-pre-release-api-design.md`

## Global Constraints

- `edition = "2024"`, `rust-version = "1.97.1"`. No `unsafe`.
- Never edit `crates/nakama-client/src/generated/`.
- Write the test first. Coverage at least 80% of lines, excluding `src/generated/` and `xtask/`.
- Files 200-400 lines typical, 800 max. Functions under 50 lines.
- Everything in the repository is in English. Conventional commits (`feat|fix|refactor|docs|test|chore|perf|ci: <description>`), each ending with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- No wire change other than the new `state=4` value.
- Stable rustdoc does not check the error code in `compile_fail,E0004` (checked on 2026-12-05 with rustc 1.99.1: a wrong code passed). A `compile_fail` doctest therefore needs a passing twin that differs only in what the attribute forbids.

## Review Focus

- **A state number the client does not know** (5, -1) in a list response reads as `None` from `state()`, and never panics. Test: Task 2, Step 1, `group_state_accessors_map_every_server_number`.
- **`Banned` with `limit` and `cursor`** pages like any other state. Test: Task 2, Step 6, two banned users with `limit` 1.
- **A ban that is lifted** (kicking a banned user) removes the user from the `Banned` list. Test: Task 2, Step 6.
- **A transport written outside the crate** that matches `Frame` without a wildcard arm fails to compile, rather than silently missing a new variant. Test: Task 1, Step 1.
- **Code outside the crate that only builds or compares the five types** (the mobile example's `ChannelType::Room`, `bevy_nakama`'s prelude test) keeps compiling. Checked by the definition of done (mobile example checks, `cargo test --workspace`).

---

### Task 1: `#[non_exhaustive]` on `Frame`, `ConnectRequest`, `ChannelType` and the storage permissions

Implementer: `nakama-porter`.

**Files:**
- Create: `crates/nakama-client/src/non_exhaustive_pins.rs`
- Modify: `crates/nakama-client/src/lib.rs` (register the module)
- Modify: `crates/nakama-client/src/transport/socket.rs` (`Frame`, `ConnectRequest`)
- Modify: `crates/nakama-client/src/socket/chat.rs` (`ChannelType`)
- Modify: `crates/nakama-client/src/client/storage.rs` (`StoragePermissionRead`, `StoragePermissionWrite`)
- Modify: `docs/follow-ups.md` (remove the `#[non_exhaustive]` item under "Before the first crates.io release")

**Interfaces:**
- Consumes: nothing.
- Produces: the five types, with the same names, paths and variants, now `#[non_exhaustive]`. Public paths: `nakama_client::transport::{Frame, ConnectRequest}`, `nakama_client::ChannelType`, `nakama_client::api::{StoragePermissionRead, StoragePermissionWrite}`.

- [ ] **Step 1: Write the pinning doctests**

Create `src/non_exhaustive_pins.rs`, made only of `//!` module docs. Register it in `lib.rs` as `#[cfg(doctest)] mod non_exhaustive_pins;`, so it exists only when rustdoc collects doctests and never shows in the public docs. The module doc says in one line why it exists: it pins that these public types stay `#[non_exhaustive]`.

It holds one pair of doctests per type. The `compile_fail` one must fail only because of the attribute, and its twin must be the same code with what the attribute requires added:

| Type | `compile_fail` doctest | Passing twin |
|---|---|---|
| `Frame` | `match` on `&Frame` with arms `Text(_)`, `Binary(_)`, `Close { .. }` only | the same, plus `_ =>` |
| `ConnectRequest` | `ConnectRequest { url: String::new(), tls: None, timeout: Duration::ZERO }` | reads `r.url`, `r.tls.is_none()` and `r.timeout` from a `&ConnectRequest` |
| `ChannelType` | `match` with `Room`, `DirectMessage`, `Group` only | the same, plus `_ =>` |
| `StoragePermissionRead` | `match` with `NoRead`, `OwnerRead`, `PublicRead` only | the same, plus `_ =>` |
| `StoragePermissionWrite` | `match` with `NoWrite`, `OwnerWrite` only | the same, plus `_ =>` |

Each doctest names its type by the public path from the Interfaces block. Use a plain `compile_fail`, with no error code (see Global Constraints).

- [ ] **Step 2: Run the doctests to see the five `compile_fail` ones fail**

Run: `cargo test -p nakama-client --doc non_exhaustive_pins`
Expected: 10 doctests run. The 5 `compile_fail` ones FAIL ("Test compiled successfully, but it's marked `compile_fail`"), and the 5 twins pass.

- [ ] **Step 3: Add `#[non_exhaustive]` to the five types, and document it**

- Add the attribute to each type.
- `Frame`'s rustdoc gains one paragraph: a `match` needs a wildcard arm, because a minor release may add variants. A transport's sink that is handed a variant it does not support returns `Error::Transport`, as for any other write failure.
- `ConnectRequest`'s rustdoc gains one sentence: the socket builds it and a transport only reads it, and a minor release may add fields.
- No other code changes. Inside the crate, the attribute changes nothing, so the existing struct literals and matches in `src/` still compile.

- [ ] **Step 4: Run the doctests and the crate's tests**

Run: `cargo test -p nakama-client --doc non_exhaustive_pins`
Expected: 10 passed.

Run: `cargo test --workspace && cargo clippy --workspace --all-targets -- -D warnings`
Expected: PASS, no warnings.

- [ ] **Step 5: Remove the follow-up and commit**

Delete the line `- Decide on \`#[non_exhaustive]\` for \`Frame\`, ...` from `docs/follow-ups.md`.

```bash
git add crates/nakama-client/src/non_exhaustive_pins.rs crates/nakama-client/src/lib.rs \
  crates/nakama-client/src/transport/socket.rs crates/nakama-client/src/socket/chat.rs \
  crates/nakama-client/src/client/storage.rs docs/follow-ups.md
git commit -m "feat: mark the transport, channel and storage permission types non_exhaustive"
```

---

### Task 2: `GroupMemberState` for the group list filters and accessors

Implementer: `nakama-porter`.

**Files:**
- Create: `crates/nakama-client/src/client/group_state.rs`: the enum, its number mapping, the `GroupUser::state()` and `UserGroup::state()` accessors (moved here from `group_members.rs`), and their unit tests.
- Modify: `crates/nakama-client/src/client/mod.rs` (`mod group_state;` and `pub use group_state::GroupMemberState;`)
- Modify: `crates/nakama-client/src/api.rs:14` (re-export `GroupMemberState` next to the storage permissions)
- Modify: `crates/nakama-client/src/client/group_members.rs` (signatures, rustdoc, unit tests; remove the moved accessors and their test)
- Modify: `crates/nakama-client/tests/common/mod.rs` (`page`, `ugroups`, `expect`)
- Modify: `crates/nakama-client/tests/group_members.rs`, `crates/nakama-client/tests/groups.rs`
- Modify: `docs/follow-ups.md` (Phase 4a section)

**Interfaces:**
- Consumes: nothing from Task 1.
- Produces:
  - `nakama_client::api::GroupMemberState`, `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] #[non_exhaustive]`, with `Superadmin = 0`, `Admin = 1`, `Member = 2`, `JoinRequest = 3`, `Banned = 4`;
  - `impl From<GroupMemberState> for i32`;
  - `pub(crate) fn GroupMemberState::from_number(n: i32) -> Option<GroupMemberState>`;
  - `Client::list_group_users(&self, session: &Session, group_id: &str, limit: Option<i32>, state: Option<GroupMemberState>, cursor: Option<&str>)`, with the return type unchanged;
  - `Client::list_user_groups(&self, session: &Session, user_id: &str, limit: Option<i32>, state: Option<GroupMemberState>, cursor: Option<&str>)`, with the return type unchanged;
  - `api::group_user_list::GroupUser::state(&self) -> Option<GroupMemberState>` and `api::user_group_list::UserGroup::state(&self) -> Option<GroupMemberState>`.

- [ ] **Step 1: Write the failing unit tests for the type and the accessors**

In `group_state.rs`'s test module:

```rust
#[test]
fn group_member_state_numbers_match_the_server() {
    use GroupMemberState::*;
    let numbers: Vec<i32> = [Superadmin, Admin, Member, JoinRequest, Banned].map(i32::from).into();
    assert_eq!(numbers, [0, 1, 2, 3, 4]);
}

#[test]
fn group_state_accessors_map_every_server_number() {
    // For both GroupUser { state, ..Default::default() } and UserGroup { state, .. }:
    // None, Some(5) and Some(-1) give None; Some(0) to Some(4) give
    // Superadmin, Admin, Member, JoinRequest and Banned, in order.
}
```

In `group_members.rs`'s test module, replace the `State` arguments of `list_group_users_sends_state_number` and `list_user_groups_encodes_the_user_id` with `GroupMemberState::JoinRequest` and `GroupMemberState::Member`, keeping their URL assertions (`state=3`, `state=2`). Change the reply assertion to `Some(GroupMemberState::Admin)`. Add:

```rust
#[tokio::test]
async fn group_lists_send_each_state_as_its_number() {
    // For each (variant, n) in [(Superadmin, 0), (Admin, 1), (Member, 2), (JoinRequest, 3), (Banned, 4)]:
    // list_group_users(.., "g1", None, Some(variant), None) sends a URL ending in "/v2/group/g1/user?state={n}",
    // list_user_groups(.., "u1", None, Some(variant), None) sends a URL ending in "/v2/user/u1/group?state={n}".
}
```

Delete `group_states_are_none_for_absent_or_unknown`, whose cases now live in `group_state_accessors_map_every_server_number`.

- [ ] **Step 2: Run the unit tests to see them fail**

Run: `cargo test -p nakama-client --lib group_`
Expected: FAIL to compile: `GroupMemberState` is not defined.

- [ ] **Step 3: Implement `group_state.rs` and switch the two methods**

- The enum's rustdoc says what each state means, and that it is the filter for `list_group_users` and `list_user_groups` and the value of `GroupUser::state()` and `UserGroup::state()`.
- `from_number` maps 0 to 4 to the variants, and anything else to `None`, as `StorageObject::permission_read()` does.
- Move both accessor `impl` blocks from `group_members.rs` here, returning `Option<GroupMemberState>` through `from_number`. Their rustdoc keeps "`None` when the server sent none or a value this client does not know".
- In `group_members.rs`, both methods take `state: Option<GroupMemberState>` and pass `state.map(i32::from)` to `page_query`. Drop the `group_user` and `user_group` imports.
- Rustdoc of both methods:
  - `list_group_users`: `state` keeps only members in that state. `None` lists every state except `Banned`, and `Banned` lists the group's banned users. Replace the line "the list holds superadmins, admins, members and join requests, not banned users" accordingly.
  - `list_user_groups`: `None` lists every state except `Banned`. `Banned` lists nothing in Nakama 3.42, because the server stores a ban only on the group's side.

- [ ] **Step 4: Run the unit tests to see them pass**

Run: `cargo test -p nakama-client --lib group_`
Expected: PASS.

- [ ] **Step 5: Move the live tests and their helpers to `GroupMemberState`**

`tests/common/mod.rs`: `page` and `ugroups` take `state: Option<GroupMemberState>`, and `expect` takes `want: Option<GroupMemberState>`. `tests/group_members.rs` and `tests/groups.rs` import `nakama_client::api::GroupMemberState` in place of `group_user::State` and `user_group::State`. An alias `use nakama_client::api::GroupMemberState as State;` is fine if it keeps the diff small.

Run: `cargo test -p nakama-client --tests --no-run`
Expected: compiles.

- [ ] **Step 6: Write the live test for the `Banned` filter**

In `tests/group_members.rs`, marked `#[ignore = "needs Nakama server: cargo xtask itest"]` like its neighbours:

```rust
async fn banned_users_are_listed_only_with_the_banned_filter() {
    // s creates an open group; m and n join; s bans m, then n.
    // list_group_users(s, group, Some(1), Some(Banned), None): one user, a non-empty cursor,
    //   and that user's state() is Some(GroupMemberState::Banned).
    // The next page with that cursor (same limit and filter): the other banned user,
    //   so the two pages together hold exactly m and n.
    // expect(&client, &s, &id, &m, None): the default list does not show m.
    // ugroups(&client, &m, &m.user_id(), None, Some(Banned), None) is empty (Nakama 3.42),
    //   and so is the same call with None.
    // s kicks m (which lifts the ban): the Banned list now holds only n.
}
```

- [ ] **Step 7: Run the live tests**

Run: `cargo xtask itest`
Expected: PASS, including `banned_users_are_listed_only_with_the_banned_filter` and every existing group test. If Docker is unavailable, report the live run as not run.

- [ ] **Step 8: Update the follow-ups and commit**

In `docs/follow-ups.md`, "Phase 4a leftovers":
- Delete the `list_group_users` item that starts "`list_group_users` takes the proto's typed `State` enum".
- Add: "Draft the upstream issue for the maintainer to file: Nakama 3.42 `ListUserGroups` accepts `state=4`, but a ban stores only the group-to-user edge, so that filter always lists nothing (v3.42.0 `server/api_group.go:817-821`, `server/core_group.go:870-873`). The client rustdoc already pins it."

```bash
git add crates/nakama-client/src/client/group_state.rs crates/nakama-client/src/client/mod.rs \
  crates/nakama-client/src/api.rs crates/nakama-client/src/client/group_members.rs \
  crates/nakama-client/tests/common/mod.rs crates/nakama-client/tests/group_members.rs \
  crates/nakama-client/tests/groups.rs docs/follow-ups.md
git commit -m "feat: filter and read group membership with GroupMemberState, including Banned"
```

---

### Task 3: Record the decisions that change no code

Implementer: `general-purpose`.

**Files:**
- Modify: `docs/follow-ups.md`

**Interfaces:**
- Consumes: Tasks 1 and 2 have already removed their own items.
- Produces: nothing for later tasks.

- [ ] **Step 1: Edit `docs/follow-ups.md`**

- "Before the first crates.io release": delete the item "Decide whether to rename the Bevy `MatchmakerMatched` message ...", and delete the item "Consider a typed `list_parties` cursor ...".
- "Phase 3b leftovers (low priority)": add, next to the item about heroiclabs/nakama#2605: "Consider a typed `list_parties` pager, as a new method next to `list_parties`, that keeps the cursor with its `limit`, `open` and `query`. It adds to the API without breaking it."
- "Phase 4b leftovers": in the item "Consider a non-breaking accessor that exposes the raw store code ...", drop "before 1.0" and add: "The generated `store` fields are `i32`, so keeping the number at decode changes no type."

- [ ] **Step 2: Check and commit**

Run: `git diff docs/follow-ups.md`
Expected: only the edits above. No other file changed.

```bash
git add docs/follow-ups.md
git commit -m "docs: record the kept API names and the additive follow-ups before 0.1.0"
```
