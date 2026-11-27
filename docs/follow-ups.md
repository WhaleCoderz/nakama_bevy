# Follow-ups

Open items from the reviews of PRs #1 and #2 (phases 1 and 2) and of phase 3a (the realtime socket). They live here until they are filed as GitHub issues. Remove an item when it ships or moves to an issue.

## Phase 3b (chat, parties, streams)

- Redact party join tokens in `Debug`, as phase 3a did for the matchmaker and match-join tokens.
- Add tests for the Bevy forwarder's `Lagged` warning and for `NakamaPlugin::with_socket_config`.
- Make the `realtime_match` example call `disconnect()` before `AppExit`, so the close frame does not race process exit.
- Fix the `SocketTransport` close-contract rustdoc (`transport/socket.rs`). The stream half is dropped before the driver calls `poll_close` on the sink, not after.
- Declare `tokio = "1.47"` in `nakama-client`'s dev-dependencies. The driver tests use `poll_proceed`, which arrived in 1.47.
- `tests/account.rs::delete_account_then_get_account_fails` once got 401 instead of 404 under `cargo xtask itest`. Pin which status Nakama 3.42 returns right after an account is deleted.

## Phase 4 (social and data, REST RPC)

- `xtask/src/routes_gen.rs` maps `RpcFunc` to Bearer auth even when it is called with an `http_key`. Revisit this when porting REST RPC.
- Settle the public ergonomics of the proto wrapper types, such as `Option<pbjson_types::StringValue>`, before more endpoints expose them.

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
- Decide on `#[non_exhaustive]` for `Frame` and `ConnectRequest`.
- Decide whether to rename the Bevy `MatchmakerMatched` message so it matches its siblings' suffix style.
- Verify the socket's dial race on Windows and macOS.

## xtask (low priority)

- `cargo xtask codegen` wipes `src/generated/` before the generation succeeds.
- `cargo xtask itest` has three problems:
  - Ctrl-C (SIGTERM) reaches only xtask;
  - a `--` test filter drops every test;
  - `COMPOSE_FILE` is a relative path, so the command must run from the repository root.
- `cargo xtask parity` should check that the test paths `PARITY.md` cites exist.
