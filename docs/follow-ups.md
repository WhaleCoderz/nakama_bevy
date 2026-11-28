# Follow-ups

Open items from the reviews of the phases so far, from phase 1 to phase 4a (friends, groups and notifications). They live here until they are filed as GitHub issues. Remove an item when it ships or moves to an issue.

## Phase 4 (social and data, REST RPC)

- `xtask/src/routes_gen.rs` maps `RpcFunc` to Bearer auth even when it is called with an `http_key`. Revisit this when porting REST RPC.

## Phase 4a leftovers (friends, groups, notifications)

- Draft the upstream issue for the maintainer to file: Nakama 3.42 `ListFriendsOfFriends` cursor paging skips the entries of every referrer except the cursor's (v3.42.0 `server/core_friend.go:384`). The client rustdoc already warns about it.
- Draft the upstream issue for the maintainer to file: Nakama 3.42 `ListGroups` with `open` and `lang_tag` set orders by `(state, edge_count, lang_tag, id) DESC`, but its cursor compares a differently ordered tuple ascending (v3.42.0 `server/core_group.go:1745-1762`). The client rustdoc already warns about it.
- `list_group_users` takes the proto's typed `State` enum, which stops at 3 (join request). The 3.42 server also accepts `state=4` and then lists banned users, which the typed filter cannot express. Decide before 1.0 whether to expose it.
- `create_group` and `update_group` with a `lang_tag` longer than 18 characters get a 500 from the server. `lang_tag` is `VARCHAR(18)` (v3.42.0 `migrate/sql/20180103142001_initial_schema.sql:186`), and the server checks no length before the INSERT. The limit is not pinned or documented.
- The codegen wrapper mapping (`xtask/src/codegen.rs`) has a comment about the 64-bit wrappers' JSON form only. `BytesValue` and string-encoded numbers also differ from proto3 JSON, and no guard would catch a proto bump that starts using one in a JSON body. Consider an xtask check or a golden-bytes protobuf test, since today only the live itest would catch a wire change.
- No live test sends a wrapper `Some(false)` over the JSON socket. The live JSON-protocol tests do not exercise a presence case, so today only the unit tests cover it.

## Phase 4b (purchases)

- Decoding ignores unknown enum values and maps them to variant 0. For `StoreProvider`, variant 0 is `APPLE_APP_STORE`, a real store. Purchase validation must not trust a defaulted store value.

## Phase 5 (mobile)

- CI never builds the `platform-verifier` feature for a mobile target. Android is where its JNI setup matters.
- Bound each socket write, for example by `request_timeout`, and close with 4001 when it runs out. The command queue is unbounded, so that the frames leave in call order, and this bound is also what caps its memory while a write stalls.
- Add a receive-idle watchdog. A game that streams match data never sends the idle ping, so a connection that dies silently mid-match is not reported.
- Refresh and retry once after a 401 on socket connect, as HTTP bearer calls already do. Clock skew on mobile causes it.
- Verify the resume ping on a real Android and iOS device.

## Before the first crates.io release

- Add a contact method to `CODE_OF_CONDUCT.md`. Its placeholder reads `[maintainer: add a contact method before the first release]`.
- Enable GitHub private vulnerability reporting, which `SECURITY.md` points to.
- Write a README section on the realtime socket.
- Decide on `#[non_exhaustive]` for `Frame`, `ConnectRequest` and `ChannelType`.
- Decide whether to rename the Bevy `MatchmakerMatched` message so it matches its siblings' suffix style.
- Consider a typed `list_parties` cursor that carries its own `limit`, `open` and `query`, so a mismatched reuse cannot happen through this crate.
- Verify the socket's dial race on Windows and macOS.
- `Client::list_groups` takes six positional `Option`s (`name`, `lang_tag`, `members`, `open`, `limit`, `cursor`), so a swapped `members` and `limit`, or `name` and `lang_tag`, compiles silently. Consider a filter struct before 1.0.

## xtask (low priority)

- `cargo xtask codegen` wipes `src/generated/` before the generation succeeds.
- `cargo xtask itest` has three problems:
  - Ctrl-C (SIGTERM) reaches only xtask;
  - a `--` test filter drops every test;
  - `COMPOSE_FILE` is a relative path, so the command must run from the repository root.
- `cargo xtask parity` should check that the test paths `PARITY.md` cites exist.

## Phase 3b leftovers (low priority)

- Consider `clippy::too_many_lines` with `too-many-lines-threshold = 50` in `clippy.toml`, to enforce the function-length rule mechanically.
- Move `unexpected` and `message_name` out of `socket/matches.rs`, now that chat and party use them too.
- Nakama `master` fixed the `list_parties` cursor `open` check after 3.42.0 (heroiclabs/nakama#2605). Once a release includes it, bump `tests/server` and revisit the `list_parties` rustdoc warning.
- `tests/socket_config.rs` `accept()` and `read()` have no timeout.
- Live pins still missing:
  - `count_multiple` sent live;
  - chat history `limit` 0 and 101, and a cursor reused with the other `forward`;
  - the `list_parties` default limit of 10.
