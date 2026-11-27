# Follow-ups

Open items from the reviews of PRs #1 and #2 (phases 1 and 2). They live here until they are filed as GitHub issues. Remove an item when it ships or moves to an issue.

## Phase 3 (realtime)

- The `session_logout` rustdoc should say that an expiring token triggers a `SessionRefreshed` broadcast just before the logout. A game that saves tokens on that message would save tokens that are revoked a moment later.
- `tests/link.rs::unlink_rejects_unconfigured_provider` pins 403/7, which is probably Nakama's catch-all answer. Strengthen it, or also cite the unit test `unlink_builds_request` in the `PARITY.md` row.
- `bevy_nakama`:
  - document that the plugin needs `TaskPoolPlugin`, because it uses `IoTaskPool`;
  - consider a public `SystemSet` so games can order their systems against the bridge.

## Phase 4 (social and data, REST RPC)

- `xtask/src/routes_gen.rs` maps `RpcFunc` to Bearer auth even when it is called with an `http_key`. Revisit this when porting REST RPC.
- Settle the public ergonomics of the proto wrapper types, such as `Option<pbjson_types::StringValue>`, before more endpoints expose them.

## Phase 4b (purchases)

- Decoding ignores unknown enum values and maps them to variant 0. For `StoreProvider`, variant 0 is `APPLE_APP_STORE`, a real store. Purchase validation must not trust a defaulted store value.

## Phase 5 (mobile)

- CI never builds the `platform-verifier` feature for a mobile target. Android is where its JNI setup matters.

## Before the first crates.io release

- Add a contact method to `CODE_OF_CONDUCT.md`. Its placeholder reads `[maintainer: add a contact method before the first release]`.
- Enable GitHub private vulnerability reporting, which `SECURITY.md` points to.

## xtask (low priority)

- `cargo xtask codegen` wipes `src/generated/` before the generation succeeds.
- `cargo xtask itest` has three problems:
  - Ctrl-C (SIGTERM) reaches only xtask;
  - a `--` test filter drops every test;
  - `COMPOSE_FILE` is a relative path, so the command must run from the repository root.
