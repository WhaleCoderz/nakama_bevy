# Pre-0.1.0 public API decisions — design

- Status: approved by the maintainer on 2026-12-05, amended the same day (the response-side `state()` accessors, item 4).
- Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`.
- Follow-ups in scope (`docs/follow-ups.md`): the three API items in the pre-release list (`#[non_exhaustive]`, the Bevy `MatchmakerMatched` name, the `list_parties` cursor), the `list_group_users` banned-state item, and the raw store code item.

## 1. Intent

Both crates are about to get their first crates.io release. Any public-API change after 0.1.0 that breaks callers needs a new minor version, so the open API questions whose answer would break callers are settled now. A question whose answer can be added later without breaking anything stays out of this round.

Each item was decided with the maintainer on 2026-12-05.

## 2. Goals, non-goals, anti-goals

**Goals**

- **G1.** Mark `Frame`, `ConnectRequest`, `ChannelType`, `StoragePermissionRead` and `StoragePermissionWrite` `#[non_exhaustive]`.
- **G2.** Replace the generated `State` filters of `list_group_users` and `list_user_groups` with one crate-owned `#[non_exhaustive]` enum, `GroupMemberState`, that adds `Banned`. The response accessors `GroupUser::state()` and `UserGroup::state()` return it too.
- **G3.** Record the items decided as "no change" (the `MatchmakerMatched` name, the `list_parties` signature) and the item deferred (the raw store code), so `docs/follow-ups.md` no longer lists them as open.

**Non-goals.** Each can be added in a 0.1.x release without breaking callers.

- A typed `list_parties` pager that keeps the cursor with its `limit`, `open` and `query`. It would be a new method next to `list_parties`.
- An accessor for the raw store code of a validated purchase or subscription. The generated `store` fields are `i32`, so a later decode change can keep the number without changing any type.
- A public constructor for `ConnectRequest`.

**Anti-goals**

- No edit to `crates/nakama-client/src/generated/`.
- No wire change other than the new `state=4` value.

## 3. Constraints

The `AGENTS.md` rules and definition of done apply: test first, coverage at least 80% of lines, files and functions within their limits, every command in Commands passing, the mobile example's checks included.

## 4. Approaches

**Item 1: `#[non_exhaustive]` on the five types.**
- *Chosen: add it to all five.* `Frame` may gain variants such as `Ping`/`Pong`, `ConnectRequest` may gain fields such as extra headers, and games match on the `StoragePermissionRead`/`Write` that `StorageObject` returns. The crate already marks its error enums and `RealtimeEvent` this way.
- *Rejected: leave them exhaustive.* Every new variant or field would then break callers.
- Cost: code outside the crate can no longer build a `ConnectRequest` with a struct literal. Today only `src/` builds one (`socket/mod.rs`, plus tests inside `src/`), and no code outside the crate matches on any of the five types.

**Item 2: the Bevy `MatchmakerMatched` message.**
- *Chosen: keep the name.* It is Nakama's realtime message name, the core's `RealtimeEvent::MatchmakerMatched`, and nakama-cpp's `onMatchmakerMatched`, so a reader coming from Nakama's docs finds it. It already follows the past-tense pattern of `PartyJoined` and `PartyClosed`.
- *Rejected: rename it to `MatchmakerMatchFound`.* That would avoid sharing a name with the core type it wraps, but the clash only happens when both are imported by name, and the compiler reports it at once.

**Item 3: the `list_parties` cursor.**
- *Chosen: keep `list_parties` as it is.* Like every other paged method in the crate, and like the proto, it takes the cursor as a plain string: ten other methods take an `Option<&str>`, and the rest take a request struct with a `cursor` field. A typed pager can come later as a new method without breaking anything, and Nakama `master` already tightened the server-side check (heroiclabs/nakama#2605).
- *Rejected: return an opaque cursor now, with a `list_parties_next`.* It would be the only paged method that differs, it would stop returning the proto's `PartyList`, and its shape would be locked in at 0.1.0.

**Item 4: the group state filter.**
- *Chosen: a crate-owned `GroupMemberState` with `Banned`, shared by both methods.* The proto field is `Int32Value`, and the 3.42 server accepts 0 to 4 on both routes (`server/api_group.go:673-677`, `:817-821`). Without a filter it lists states 0 to 3 only (`server/core_group.go:1420`, `:1561`), so `state=4` is the only way to list a group's banned users. The generated enums stop at 3 and cannot gain a variant, so adding `Banned` after 0.1.0 would mean changing the parameter type.
- On `list_user_groups`, `Banned` lists nothing in 3.42. A ban deletes the edges in both directions and writes back only the group-to-user edge (`server/core_group.go:846-855`, `:870-873`), while `list_user_groups` reads the user-to-group edges. The shared type is kept anyway: the server accepts the value, and a later server that also stores the user's side would work with no change here. The rustdoc and a live test pin the empty result.
- *Rejected: `Option<i32>`, as in the proto.* Callers would pass bare numbers, and a wrong one would only show up as a 400 from the server.
- *Rejected: keep the generated enums.* Banned users would stay out of reach until a breaking release.
- *Rejected: a second filter type without `Banned` for `list_user_groups`.* It would add a public type to hide a value the server accepts.
- *Chosen: `GroupUser::state()` and `UserGroup::state()` return `Option<GroupMemberState>`.* Both accessors already exist and return the generated enums, so a banned row (state 4) reads as `None`, as if its state were unknown. Changing their return type after 0.1.0 would break callers.
- *Rejected: keep the accessors and add a second one later.* That leaves two accessors for the same field, and the obvious one keeps answering `None` for a banned row.

**Item 5: the raw store code.** Deferred, not designed here (see the non-goals). It stays in `docs/follow-ups.md`.

## 5. Design

### 5.1 `#[non_exhaustive]`

Add the attribute to:
- `Frame` and `ConnectRequest` in `crates/nakama-client/src/transport/socket.rs`;
- `ChannelType` in `crates/nakama-client/src/socket/chat.rs`;
- `StoragePermissionRead` and `StoragePermissionWrite` in `crates/nakama-client/src/client/storage.rs`.

`Frame`'s rustdoc tells transport authors that a `match` needs a wildcard arm, and what the transport should do with a variant it does not know.

Each type gets a test that fails without the attribute: an exhaustive `match`, or for `ConnectRequest` a struct literal, written as a `compile_fail` doctest. Doctests compile as a separate crate, so the attribute applies to them.

### 5.2 `GroupMemberState`

```rust
/// A user's state in a group, as a filter for `list_group_users` and `list_user_groups`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GroupMemberState {
    Superadmin = 0,
    Admin = 1,
    Member = 2,
    JoinRequest = 3,
    Banned = 4,
}

impl From<GroupMemberState> for i32 { /* the discriminant */ }
```

- It is exported from `nakama_client::api`, next to `StoragePermissionRead` and `StoragePermissionWrite`, the crate's other typed versions of proto `Int32Value` fields.
- `GroupUser::state()` and `UserGroup::state()` return `Option<GroupMemberState>`: `None` when the server sent no state or a number this client does not know, as `StorageObject::permission_read()` does. The number-to-variant mapping stays crate-private, so no public `TryFrom<i32>` is added.
- `list_group_users` and `list_user_groups` take `state: Option<GroupMemberState>` and send it as its number. The other parameters do not change.
- Both methods' rustdoc says that `None` lists every state except `Banned`.
  - `list_group_users`: `Banned` lists the group's banned users.
  - `list_user_groups`: `Banned` lists nothing in Nakama 3.42, because the server stores a ban only on the group's side.
- Tests:
  - unit: both methods send `state=4` for `Banned`, and each other variant as its number;
  - unit: both accessors map 0 to 4 to their variants, and an absent state or 5 to `None`;
  - live, after `ban_group_users`:
    - `list_group_users` with `Banned` lists the banned user, whose `state()` is `Some(GroupMemberState::Banned)`, and with `None` does not list them;
    - `list_user_groups` for that user lists nothing, with `Banned` and with `None`;
  - the existing tests and `tests/common` move from `group_user::State` and `user_group::State` to `GroupMemberState`.

The generated enums stay in `api` and are unchanged.

### 5.3 Recording the decisions in `docs/follow-ups.md`

- Remove the `#[non_exhaustive]`, `MatchmakerMatched` and `list_group_users` state items.
- Reword the `list_parties` item: a typed pager is a possible additive method, not a pre-release decision.
- Keep the raw store code item, and say that adding it later breaks nothing because the generated `store` fields are `i32`.
- Add an upstream issue for the maintainer to file: 3.42 `ListUserGroups` accepts `state=4`, but a ban stores only the group-to-user edge, so that filter always lists nothing (v3.42.0 `server/api_group.go:817-821`, `server/core_group.go:870-873`).

`PARITY.md` has no row to change, and `bevy_nakama` needs no change: its prelude re-exports neither the storage permissions nor the group filters.

## 6. Left to the builder

- The wording of `Frame`'s rustdoc for an unknown variant.
- Where the `compile_fail` doctests live, provided a reader of the public docs does not trip over them (a private item's doc comment is fine).
- The test names and the order of the commits.
