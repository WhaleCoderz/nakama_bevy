# Follow-ups

Open items from the reviews of the phases so far, from phase 1 to phase 4b (friends, groups, notifications, storage, leaderboards, tournaments, RPC, purchases and subscriptions). They live here until they are filed as GitHub issues. Remove an item when it ships or moves to an issue.

## Phase 4a leftovers (friends, groups, notifications)

- Draft the upstream issue for the maintainer to file: Nakama 3.42 `ListFriendsOfFriends` cursor paging skips the entries of every referrer except the cursor's (v3.42.0 `server/core_friend.go:384`). The client rustdoc already warns about it.
- Draft the upstream issue for the maintainer to file: Nakama 3.42 `ListGroups` with `open` and `lang_tag` set orders by `(state, edge_count, lang_tag, id) DESC`, but its cursor compares a differently ordered tuple ascending (v3.42.0 `server/core_group.go:1745-1762`). The client rustdoc already warns about it.
- `list_group_users` takes the proto's typed `State` enum, which stops at 3 (join request). The 3.42 server also accepts `state=4` and then lists banned users, which the typed filter cannot express. Decide before 1.0 whether to expose it.
- `create_group` and `update_group` with a `lang_tag` longer than 18 characters get a 500 from the server. `lang_tag` is `VARCHAR(18)` (v3.42.0 `migrate/sql/20180103142001_initial_schema.sql:186`), and the server checks no length before the INSERT. The limit is not pinned or documented.
- The codegen wrapper mapping (`xtask/src/codegen.rs`) has a comment about the 64-bit wrappers' JSON form only. `BytesValue` and string-encoded numbers also differ from proto3 JSON, and no guard would catch a proto bump that starts using one in a JSON body. Consider an xtask check or a golden-bytes protobuf test, since today only the live itest would catch a wire change.
- No live test sends a wrapper `Some(false)` over the JSON socket. The live JSON-protocol tests do not exercise a presence case, so today only the unit tests cover it.

## Phase 4 data half leftovers (storage, leaderboards, tournaments, RPC)

- The socket's `rpc` takes `http_key: &str`, and the derived `Debug` of `api::Rpc` prints it. Consider `HttpKey` there too.
- Rename the request layer's `bearer` parameter (in `client/request.rs` and its callers) to `credential`, since it now also carries the HTTP key.
- An out-of-range enum value in a request body (for example `operator: 9`) surfaces as `Error::Internal("failed to encode request body: ...")` and sends nothing. `Error::InvalidArgument` would fit better.
- A storage read with an empty `user_id` addresses objects the server runtime owns. The rustdoc states this, but no live test pins it, because creating a server-owned object needs the console API or a runtime RPC.
- Three facts are cited from the 3.42 source and not pinned live:
  - the default `limit` of 100 for `list_tournaments` and `list_tournament_records_around_owner`, which needs more than 100 items;
  - `expiry` selecting a past reset window on leaderboards and tournaments with a reset schedule, which needs a reset period to elapse;
  - the matchmaker stats `{}` answer for a server with no matchmaking history, which the shared test server cannot guarantee.
- `path_segment` (which rejects `/`, `.` and `..` in a path id) covers storage, leaderboards and tournaments, and the RPC id has its own segment check. The phase 4a group and user path ids (`client/group.rs`, `client/group_members.rs`) and the chat channel id (`client/chat.rs`) still go through `expand_path` alone. Redirects are not followed, so a bad id there gets an error status rather than `Error::InvalidArgument`. Decide whether to check them too, for a clearer error.
- Draft the upstream issue for the maintainer to file: Nakama 3.42 answers a negative leaderboard `score` or `subscore` with 500 `Internal` instead of 400, because a DB `CHECK` violation causes it (v3.42.0 `server/core_leaderboard.go:531-533`). `Decrement` with a negative score raises the stored score. The client rustdoc already pins it.
- Draft the upstream issue for the maintainer to file: Nakama 3.42 answers a malformed `ListLeaderboardRecordsAroundOwner` cursor with 500 `Internal`, while the list route answers 400 `Cursor is invalid or expired.` (v3.42.0 `server/core_leaderboard.go:904-905`, `server/api_leaderboard.go:279`). The client rustdoc already pins it.
- Draft the upstream issue for the maintainer to file: on an ascending tournament with `join_required`, a `Best` write never stores a positive score. The join inserts score 0 and `Best` is `LEAST` (v3.42.0 `server/core_tournament.go:136-141`, `:486`). The client rustdoc already pins it.
- Draft the upstream issue for the maintainer to file: Nakama 3.42 `DeleteTournamentRecord` maps errors through the leaderboard sentinels, so an unknown or authoritative tournament gets 500 `Error deleting score from tournament.` (v3.42.0 `server/api_tournament.go:69-72` against `server/core_tournament.go:640-646`). The client rustdoc already pins it. The expected answers are 404 `NotFound` for an unknown tournament and 400 for an authoritative one.
- Draft the upstream issue for the maintainer to file: past `max_num_score`, a `join_required` tournament write gets 200 with the unchanged record, while the no-join path gets 400 (v3.42.0 `server/core_tournament.go:527-529`). The client rustdoc already pins it.
- Draft the upstream issue for the maintainer to file: Nakama 3.42 answers a malformed `ListTournaments` cursor with 500 `Unknown` (v3.42.0 `server/api_tournament.go:250-258`). The client rustdoc already pins it.
- `Query::optional(Some(""))` sends the key with an empty value (`user_id=`, `cursor=`), as the "a `Some` always sends one" rule says. Only `list_matches` (`label=`) and `list_groups` pin what the server does with an empty key. Pin the others, or decide whether `Some("")` should send no key for string fields.
- A runtime before-hook that rejects a bearer call with `Unauthenticated` produces a 401, which bearer calls answer with one refresh and resend. Decide whether to resend only after the server's own token rejection, as `rpc` does.
- `tests/tournaments.rs` lists by fixed categories (0, 10, 20-22, 30, 50, 127) and `list_limits_and_cursor` assumes a fresh server: a manual rerun on the same server, or within the same second, can fail. Use a per-run category, or narrow by the run's ids.
- `tests/tournaments.rs` and `tests/tournament_records.rs` duplicate the score, record, write and list helpers; move them to `tests/common`. `client/tournament.rs` is 574 lines, about 230 of them tests; move the tests to `client/tournament/tests.rs`, as `client/link/tests.rs` does.
- `tests/server/main.go`: `InitModule` (75 lines) and `rpcCreateTournament` (55 lines) are over the 50-line function limit.

## Phase 4b leftovers (purchases, subscriptions)

- Draft the upstream issue for the maintainer to file: `ValidatedPurchase.store` and `ValidatedSubscription.store` are typed as the closed `StoreProvider` enum, which has 5 values, yet the field is documented to carry a runtime IAP provider's code (`proto/api/api.proto:1349` and `:1426`), and 3.42 emits codes up to the int16 range (v3.42.0 `server/iap_provider_registry.go:64-69`). Live, the test provider sends `"store":100`. A client with a closed enum loses the code; this client decodes it to 0, `APPLE_APP_STORE`. The client rustdoc already pins it and tells callers to read `provider`. Suggested fix: an `int32` field, or a separate `store_code`.
- Consider a non-breaking accessor that exposes the raw store code of a validated purchase or subscription before 1.0. It would also cover a subscription whose provider is no longer registered: it comes back with an empty `provider` and `store` 0, so it cannot be told apart from an App Store row (v3.42.0 `server/core_subscription.go:242`, `:762`).
- Draft the upstream issue for the maintainer to file: the 3.42 `ListSubscriptions` error says `Invalid limit - limit must be between 1 and 1000.`, while the handler enforces 1-100 (v3.42.0 `server/api_subscription.go:224-225`). The client rustdoc already pins it.
- Draft the upstream issue for the maintainer to file: `ListSubscriptions` returns `ErrSubscriptionsListInvalidCursor` without a gRPC status (v3.42.0 `server/api_subscription.go:230-233`, `server/core_subscription.go:47`), so a malformed cursor gets 500 `Unknown` `subscriptions list cursor invalid` instead of 400. The client rustdoc already pins it.
- Draft the upstream issue for the maintainer to file: stored subscriptions double-encode `raw_response` and `raw_notification`. `upsertSubscription` stores `to_jsonb(text)`, which is a JSON string (v3.42.0 `server/core_subscription.go:888`, `:896-897`), while purchases cast to `::jsonb` (v3.42.0 `server/core_purchase.go:1051`). As a result, `provider_response` differs between `persist` true and false, and an absent notification reads as `"\"{}\""`.
- No live test exercises a store route's success path for Apple, Google, Huawei, Samsung or Facebook Instant. Such tests would show the decoded `validated_purchases`, `persist` and `seen_before`, and whether the server reads each store-specific body key. They need store sandbox credentials, which must never be committed. Today these routes are verified only by unit tests that pin the exact request bodies.

- No test asserts the wire `"store":100`. A recording `HttpTransport` around `ReqwestTransport` (with `Client::with_transport`) could pin it.
- Move the `client/purchase.rs` unit tests to `client/purchase/tests.rs` if the file passes about 450 lines, as `client/link/tests.rs` does.

## Phase 5 (mobile)

- The resume ping is verified on the Android emulator. Check it on a real Android phone and an iOS device.
- No log-capture test covers the socket's 401 → refresh → retry path. Add a connect with a stale token to `crates/nakama-client/tests/realtime_logs.rs::token_never_logged`.
- With the heartbeat on, a game that always has a request pending never sees `SocketDisconnected`, because pending requests hold the ping (ruling R4). Mitigation: send a ping as soon as a request times out, so that repeated timeouts end in a 4000 failure.
- Socket tests still missing: a stalled `Request` write, and a stall with the heartbeat on; a 401 right after the pre-connect refresh, with exactly one `Connected`; a live assertion of exactly one `session_refreshed`; a Bevy `SessionRefreshed` test for a refresh on the socket path; an undecodable frame restarting the receive clock; a receive-only test run through to failure; a socket-side test for `SessionExpired` on connect.
- `socket/driver_tests.rs`: `h.at(5_100)` in `streaming_sends_without_replies_still_ping` runs when the clock is already at 9 000 ms, so it does nothing. `recent_send_postpones_the_ping` sends and receives at 4 000 ms, and a send alone does not postpone the ping, so its name is misleading.
- Mobile example: a `SocketConnected` lost to broadcast lag would leave `Reconnect` in `Attempting`. Call `on_connected()` on an `Ok` attempt while it is still in `Attempting`.
- iOS: the example's project points `UILaunchStoryboardName` at a `LaunchScreen` storyboard that does not exist (inherited from Bevy). Verifying the fix needs a Mac.
- CI: `mobile-android` should narrow its free-disk step to `$AGENT_TOOLSDIRECTORY/CodeQL`, so that setup-java keeps its cached JDK, and fix the step's comment. `mobile-ios` builds the example cold on every run. Check the size of the `mobile-android` rust-cache entry against the repository's 10 GB cache quota.
- Docs: the 401 rules are restated in guide chapters 2, 3 and 6 and in the nakama-client crate docs. Make chapters 3 and 6 point to chapter 2.
- The workspace `Cargo.lock` pins `pin-project-lite 0.2.18`, which is yanked; `cargo deny check` warns about it.
- Before merge: `crates/bevy_nakama/guide/04-mobile.md` (around "Skip a disconnect the game made itself") should say that a `disconnect` while the socket is down or still connecting fails with `NotConnected` and emits nothing. A game that can go offline on purpose must therefore also stop its own retry.
- Before merge: `examples/mobile/src/reconnect.rs` module doc calls `SessionExpired` "the server rejected the session", but the client detects it without asking the server. `crates/nakama-client/src/socket/heartbeat.rs` still says "Idle time before a ping", which predates the receive-idle model.
- Before merge: once CI's `mobile-ios` log is available, settle the example README's `x86_64-apple-ios` ("Intel Mac only") wording from its `lipo -info` line, and check the log for an Xcode deployment-target warning.

## Before the first crates.io release

- Make the repository public before publishing. The rustdoc and the guide link to files under `github.com/WhaleCoderz/nakama_bevy/blob/main/`, and those links fail on docs.rs while the repository is private.
- Add crates.io metadata to both crates' `Cargo.toml`: `keywords`, `categories`, `readme` and `documentation`. Today only `description` and `repository` are set.
- Set up release-plz (spec §6), which writes the `CHANGELOG.md` neither crate has yet.
- Read the rendered rustdoc (`cargo doc --open`) for both crates, and docs.rs after the first publish. Until now, reviews have read the Markdown sources only.
- Optional: add a short example to the most-used `Client` methods. Today only the crate-level quickstart has one, and the guide and examples cover the main flows.

- Add a contact method to `CODE_OF_CONDUCT.md`. Its placeholder reads `[maintainer: add a contact method before the first release]`.
- Enable GitHub private vulnerability reporting, which `SECURITY.md` points to.
- Decide on `#[non_exhaustive]` for `Frame`, `ConnectRequest`, `ChannelType`, `StoragePermissionRead` and `StoragePermissionWrite`.
- Decide whether to rename the Bevy `MatchmakerMatched` message so it matches its siblings' suffix style.
- Consider a typed `list_parties` cursor that carries its own `limit`, `open` and `query`, so a mismatched reuse cannot happen through this crate.
- Verify the socket's dial race on Windows and macOS.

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
