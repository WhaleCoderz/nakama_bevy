# Phase 4b: Purchases and Subscriptions Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bring the last 11 REST endpoints, in-app purchase and subscription validation, to Nakama 3.42 parity, so `PARITY.md` has no `todo` rows left.

**Architecture:**
- **New `Client` methods** in two modules, `client/purchase.rs` and `client/subscription.rs`, on the existing bearer pipeline (`bearer_call`, `bearer_call_at`, `expand_path`, `path_segment`), returning the generated `api::` types.
- **A fake IAP provider** named `fakestore`, registered in the test server through `initializer.RegisterIAPProvider`. It drives the full live flow without real receipts.
- **Bevy.** Nothing changes. Bevy reaches every `Client` method through the generic bridge.

**Tech Stack:** Rust 2024 and tokio; prost 0.14 and pbjson 0.9 (generated); the Docker Nakama 3.42 test server with its Go runtime module (`tests/server/`, nakama-common v1.49.0).

**Spec:** `docs/superpowers/specs/2026-12-02-purchases-subscriptions-design.md`. Its parent is `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`.

## Global Constraints

- **Crate boundaries.** `nakama-client` must not depend on Bevy, and `bevy_nakama` has no per-endpoint code.
- **Versions.** `edition = "2024"`, `rust-version = "1.97.1"`, Nakama server `3.42.0`. `cargo deny check` stays green; add no dependency.
- **No real store data.** Never commit a real receipt, purchase token, signed request or store credential. Test inputs are obviously fake strings (spec §3).
- **No outbound store calls.** A live test never makes the server call a real store. It uses only inputs the server rejects before any outbound request, or `fakestore`. Samsung has no configuration check in 3.42 (`server/core_purchase.go:504`), so its only live test is the empty-input error (spec §3).
- **Logs.** Receipts and tokens never appear in logs or `Debug` output. Request logging stays route plus status only (`client/request.rs`).
- **Proto fields.** Every method takes every field of its 3.42 proto request (spec §2 table, verbatim signatures).
- **Futures.** Every `Client` method takes `session: &Session` first and returns `impl Future<Output = Result<T, Error>> + Send + use<>`. It clones the session and builds its path and body before the `async move`, as `client/event.rs` does.
- **`persist`.** `Option<bool>`: `None` sends no `persist` key (server default `true`, `server/api_purchase.go:58`); `Some(false)` is sent.
- **Paths.** `provider` and `product_id` go through `path_segment` (rejects `/`, `.`, `..` with `Error::InvalidArgument`, no request sent), then `expand_path`.
- **Rustdoc.**
  - Every method says nakama-cpp has no counterpart, and names the nakama-dotnet method it mirrors (`ValidatePurchaseAppleAsync`, ...).
  - Every server rule a live test pins goes into the rustdoc of the method it concerns, including every fact the spec marks *confirm live*. A rule taken from source says "from the 3.42 source" and cites the file.
  - The generic methods, `get_subscription` and `list_subscriptions` tell callers to read `provider` for runtime providers and not to trust `store` there (spec §5.4).
- **Code shape.** Files 200-400 lines (800 max), functions under 50 lines, no `unsafe`, test first, coverage at least 80% of lines excluding `src/generated/` and `xtask/`. Never edit `crates/nakama-client/src/generated/`.
- **Live tests.**
  - Fresh device accounts (`common::device_session`) and unique ids (`common::unique`) for every transaction id and product id, so parallel tests never share stored rows.
  - Errors are pinned with `common::assert_api_error_message`: exact status, gRPC code and message.
  - Never loosen an assertion to make it pass. Where the server contradicts the spec, the live behaviour wins: record it in the rustdoc and in the task report.
- **Checks.** Every task runs `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`, `cargo xtask parity` and `cargo xtask itest`. Task 4 runs every command in `AGENTS.md` → Commands; coverage needs `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata`.

## Review Focus

1. **A generic payload with a nested object, an array, a bool and a null** (`{"transaction_id":..,"product_id":..,"meta":{"tags":["a","b"],"gift":true,"note":null}}`) reaches the provider intact. `fakestore` echoes the payload into `provider_response`; the live test compares parsed JSON, never text (Task 1).
2. **A receipt with quotes, a backslash, a newline and non-ASCII text** (`"olá \"r\"\\\n"`) is sent JSON-escaped and comes out of the request body byte-exact (Task 2, unit test).
3. **A product id with dots, a space and a `%`** (`com.example.monthly 50%`) reaches `get_subscription` intact through the path encoding, and dots alone pass `path_segment` (Task 3).
4. **An expired subscription** (`expiry_seconds: -60`) comes back with `active == false` and is still listed by `list_subscriptions` (Task 3).
5. **A subscription validated with `persist: Some(false)`** is not stored: `get_subscription` answers `NotFound` and the list does not contain it (Task 3, *confirm live*).

---

## File structure

| File | Responsibility |
|---|---|
| `tests/server/main.go` (or a new `tests/server/iap.go` in the same package) | the `fakestore` IAP provider and its registration in `InitModule` |
| `crates/nakama-client/src/client/purchase.rs` | `validate_purchase` and the five per-store purchase methods |
| `crates/nakama-client/src/client/subscription.rs` | `validate_subscription`, the two per-store subscription methods, `get_subscription`, `list_subscriptions` |
| `crates/nakama-client/src/client/mod.rs` | `mod` lines |
| `crates/nakama-client/tests/purchases.rs`, `tests/subscriptions.rs` | live `#[ignore]` tests |
| `crates/nakama-client/tests/common/mod.rs` | shared live helpers (a `fakestore` payload builder) |
| `PARITY.md`, `docs/follow-ups.md` | tracking and docs |

---

### Task 1: `fakestore` and generic purchase validation

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/purchase.rs`, `crates/nakama-client/tests/purchases.rs`; optionally `tests/server/iap.go`
- Modify: `tests/server/main.go`, `crates/nakama-client/src/client/mod.rs`, `crates/nakama-client/tests/common/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes: `routes::VALIDATE_PURCHASE`; `path_segment`, `expand_path`, `bearer_call_at` in `client/request.rs` / `client/refresh.rs`.
- Produces:
  - `validate_purchase(session, provider: &str, payload: pbjson_types::Struct, persist: Option<bool>) -> api::ValidateIapPurchaseResponse`: `POST /v2/iap/purchase/{provider}`, body `{"payload": {...}, "persist": ..}` (no `provider` key in the body; it is the path);
  - the `fakestore` provider, spec §5.5 verbatim: name `fakestore`; `ValidatePurchase` reads `transaction_id` and `product_id` (both required), `Environment` `SANDBOX`, `RawResponse` = the payload re-encoded as JSON; `ValidateSubscription` reads `original_transaction_id`, `product_id`, `expiry_seconds` (seconds from now, negative = expired), `Environment` `SANDBOX`, `RawResponse` = the payload JSON; `HandleNotification` returns no updates; `Code` outside the `StoreProvider` enum (0-4);
  - `common::fake_payload(pairs: serde_json::Value) -> pbjson_types::Struct` (converts a JSON object to a `Struct`; Task 3 reuses it).

- [ ] **Step 1: Write the failing unit tests** in `client/purchase.rs`:

```rust
#[tokio::test] async fn validate_purchase_posts_to_the_provider_path()
// provider "fakestore", payload {"transaction_id":"t1"}, persist None
//   → POST url ends "/v2/iap/purchase/fakestore", Bearer; json_body == {"payload":{"transaction_id":"t1"}}
// persist Some(false) → json_body == {"payload":{...},"persist":false}
// reply {"purchase":[{"transaction_id":"t1","provider":"fakestore","seen_before":true}]} decodes into .purchase[0]
#[tokio::test] async fn validate_purchase_rejects_a_bad_provider_segment()
// "a/b", ".", ".." → Error::InvalidArgument, fake.requests() is empty
```

- [ ] **Step 2: Run** `cargo test -p nakama-client client::purchase`. Expected: compile failure (method missing).
- [ ] **Step 3: Implement `validate_purchase`** in `client/purchase.rs` and add `mod purchase;` to `client/mod.rs`.
- [ ] **Step 4: Run** `cargo test -p nakama-client client::purchase`. Expected: PASS.
- [ ] **Step 5: Add `fakestore`** to the test server and register it in `InitModule` with `initializer.RegisterIAPProvider`, returning its error like the other registrations. Keep each Go file under 800 lines.
- [ ] **Step 6: Write the live `#[ignore]` tests** in `tests/purchases.rs`:

| Test | Asserts |
|---|---|
| `fakestore_purchase_is_validated` | One purchase: `transaction_id`, `product_id`, `user_id` == session user, `provider == "fakestore"`, `environment` SANDBOX, `seen_before == false`, `provider_response` parses to the sent payload (Review Focus 1). What `store` decodes to is pinned (spec §5.4) |
| `fakestore_replay_is_seen` | Same payload twice with `persist: None` → second has `seen_before == true`. A fresh transaction with `Some(false)` first, then `None` → `seen_before == false` |
| `fakestore_needs_its_fields` | A payload without `transaction_id` → the pinned error |
| `unknown_provider_is_rejected` | Provider `"nostore"` → pinned `InvalidArgument` `IAP provider not found: nostore` (`server/core_purchase.go:653`) |
| `generic_provider_edges` | Empty provider, and a provider named `apple` with a `fakestore`-shaped payload: whatever 3.42 answers is pinned (spec §5.3) |

- [ ] **Step 7: Run the per-task checks** (Global Constraints → Checks). Put each pinned fact in the rustdoc of `validate_purchase`.
- [ ] **Step 8: Update `PARITY.md`.** Set `ValidatePurchase` to `done` with `Client::validate_purchase` and its live test.
- [ ] **Step 9: Commit.** Message: `feat: add generic purchase validation and a fake IAP provider`

---

### Task 2: Per-store purchase validation

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/client/purchase.rs`, `crates/nakama-client/tests/purchases.rs`, `PARITY.md`

**Interfaces:**
- Consumes: `routes::{VALIDATE_PURCHASE_APPLE, VALIDATE_PURCHASE_GOOGLE, VALIDATE_PURCHASE_HUAWEI, VALIDATE_PURCHASE_SAMSUNG, VALIDATE_PURCHASE_FACEBOOK_INSTANT}`; the generated request structs `api::ValidatePurchase{Apple,Google,Huawei,Samsung,FacebookInstant}Request`.
- Produces (each returns `api::ValidatePurchaseResponse`):
  - `validate_purchase_apple(session, receipt: &str, persist: Option<bool>)`: `POST /v2/iap/purchase/apple`, body `{"receipt": ..}`;
  - `validate_purchase_google(session, purchase: &str, persist)`: `POST /v2/iap/purchase/google`, body `{"purchase": ..}`;
  - `validate_purchase_huawei(session, purchase: &str, signature: &str, persist)`: `POST /v2/iap/purchase/huawei`, body `{"purchase": .., "signature": ..}`;
  - `validate_purchase_samsung(session, purchase_id: &str, persist)`: `POST /v2/iap/purchase/samsung`, body `{"purchase_id": ..}` (the generated serde keeps proto field names, as `permission_read` in `client/storage.rs` shows);
  - `validate_purchase_facebook_instant(session, signed_request: &str, persist)`: `POST /v2/iap/purchase/facebookinstant`, body `{"signed_request": ..}`.

- [ ] **Step 1: Write the failing unit tests:** one per method, asserting method, path, Bearer and the exact `json_body`, with `persist: None` (key absent) on one and `Some(true)` on another; plus `apple_receipt_is_sent_escaped` with the receipt `"olá \"r\"\\\n"` → `json_body(request)["receipt"] == "olá \"r\"\\\n"` (Review Focus 2); plus one response decode (`{"validated_purchases":[{"transaction_id":"t","store":"GOOGLE_PLAY_STORE"}]}` → `store == GooglePlayStore as i32`).
- [ ] **Step 2: Run** `cargo test -p nakama-client client::purchase`. Expected: compile failure.
- [ ] **Step 3: Implement the five methods.** A private helper that posts any serializable body to a route is fine if it removes real repetition (spec §6).
- [ ] **Step 4: Run** `cargo test -p nakama-client client::purchase`. Expected: PASS.
- [ ] **Step 5: Write the live `#[ignore]` tests** in `tests/purchases.rs`. None may make the server call a store:

| Test | Asserts |
|---|---|
| `store_purchases_need_their_inputs` | Empty input per store → pinned `InvalidArgument`: Apple `Receipt cannot be empty.`, Google `Purchase cannot be empty.`, Huawei `Purchase cannot be empty.` and then `Signature cannot be empty.`, Samsung `Purchase ID cannot be empty.`, Facebook Instant `SignedRequest cannot be empty.` (`server/api_purchase.go`). Where 3.42 checks credentials before the input, the credential error is what's pinned |
| `store_purchases_need_credentials` | Non-empty fake input, no credentials in the test server → pinned `FailedPrecondition`: Apple with a receipt that has no `.` (the legacy path, `core_purchase.go:134`), Google, Huawei, Facebook Instant. Samsung is excluded (Global Constraints) |

- [ ] **Step 6: Run the per-task checks.** Put each pinned fact in the rustdoc of its method.
- [ ] **Step 7: Update `PARITY.md`.** Set the five `ValidatePurchase<Store>` rows to `done`.
- [ ] **Step 8: Commit.** Message: `feat: add per-store purchase validation`

---

### Task 3: Subscriptions

**Implementer:** `nakama-porter`

**Files:**
- Create: `crates/nakama-client/src/client/subscription.rs`, `crates/nakama-client/tests/subscriptions.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`, `PARITY.md`

**Interfaces:**
- Consumes: `routes::{VALIDATE_SUBSCRIPTION, VALIDATE_SUBSCRIPTION_APPLE, VALIDATE_SUBSCRIPTION_GOOGLE, GET_SUBSCRIPTION, LIST_SUBSCRIPTIONS}`; Task 1's `fakestore` and `common::fake_payload`.
- Produces:
  - `validate_subscription(session, provider: &str, payload: pbjson_types::Struct, persist: Option<bool>) -> api::ValidateIapSubscriptionResponse`: `POST /v2/iap/subscription/{provider}`;
  - `validate_subscription_apple(session, receipt: &str, persist) -> api::ValidateSubscriptionResponse`: `POST /v2/iap/subscription/apple`;
  - `validate_subscription_google(session, receipt: &str, persist) -> api::ValidateSubscriptionResponse`: `POST /v2/iap/subscription/google`, body `{"receipt": ..}`;
  - `get_subscription(session, product_id: &str) -> api::ValidatedSubscription`: `GET /v2/iap/subscription/{productId}`, no body;
  - `list_subscriptions(session, limit: Option<i32>, cursor: Option<&str>) -> api::SubscriptionList`: `POST /v2/iap/subscription`, body `{"limit": .., "cursor": ..}` with absent keys for `None`.

- [ ] **Step 1: Write the failing unit tests:** method, path, Bearer and exact body for each; `get_subscription("com.example.monthly 50%")` → url ends `/v2/iap/subscription/com.example.monthly%2050%25` (Review Focus 3); `get_subscription` and `validate_subscription` reject `"a/b"`, `"."`, `".."` with no request; `list_subscriptions(None, None)` → body `{}`; `list_subscriptions(Some(10), Some("c"))` → body `{"limit":10,"cursor":"c"}`.
- [ ] **Step 2: Run** `cargo test -p nakama-client client::subscription`. Expected: compile failure.
- [ ] **Step 3: Implement the five methods** in `client/subscription.rs` and add `mod subscription;`.
- [ ] **Step 4: Run** `cargo test -p nakama-client client::subscription`. Expected: PASS.
- [ ] **Step 5: Write the live `#[ignore]` tests** in `tests/subscriptions.rs`:

| Test | Asserts |
|---|---|
| `fakestore_subscription_round_trip` | Validate with `expiry_seconds: 3600` → `active == true`, `provider == "fakestore"`, `original_transaction_id` and `product_id` as sent; then `get_subscription(product_id)` returns the same ids, and `list_subscriptions(None, None)` contains it |
| `expired_subscription_is_inactive` | `expiry_seconds: -60` → `active == false`, still listed (Review Focus 4) |
| `unpersisted_subscription_is_not_stored` | `persist: Some(false)` → `get_subscription` answers the pinned `NotFound` (`subscription not found`, `server/core_subscription.go:48`), and the list lacks it (Review Focus 5) |
| `unknown_product_is_not_found` | A fresh product id → the same pinned `NotFound` |
| `list_subscriptions_pages` | Three subscriptions, `limit: Some(2)` → 2 rows and a cursor; the cursor returns the third. Limit `0` and `101` → pinned `InvalidArgument` (the 3.42 text says "between 1 and 1000" while enforcing 1-100: pin the exact text) |
| `store_subscriptions_need_inputs_and_credentials` | Apple and Google: empty receipt → `Receipt cannot be empty.`; non-empty fake input → pinned `FailedPrecondition` (Apple receipt without `.`; Google `Google IAP is not configured.`) |
| `generic_subscription_edges` | Unknown provider → `IAP provider not found: <name>` (`core_subscription.go:601`); empty provider, empty product id, and a provider named `apple` with a `fakestore`-shaped payload → whatever 3.42 answers, pinned (spec §5.3) |

- [ ] **Step 6: Run the per-task checks.** Put each pinned fact in the rustdoc, including the `store` versus `provider` note (spec §5.4).
- [ ] **Step 7: Update `PARITY.md`.** Set the five subscription rows to `done`. `grep -c '| todo |' PARITY.md` should print 0.
- [ ] **Step 8: Commit.** Message: `feat: add subscription validation, get and list`

---

### Task 4: Docs and definition of done

**Implementer:** `general-purpose`

**Files:**
- Modify: `docs/follow-ups.md`

- [ ] **Step 1: Update `docs/follow-ups.md`**, one line each in the file's style:
  - rewrite or remove the "Phase 4b (purchases)" item on a defaulted `store`, using what Tasks 1 and 3 pinned;
  - add the upstream text issue: the 3.42 `ListSubscriptions` limit error says "between 1 and 1000" while the handler enforces 1-100 (`server/api_subscription.go:225`), if Task 3 pinned it;
  - add every item a Task 1-3 report deferred beyond this branch (the controller gives the list).
- [ ] **Step 2: Run every command in `AGENTS.md` → Commands,** with the LLVM variables for coverage and `cargo xtask commits main`. Expected: every command exits 0, coverage at least 80% of lines, and `grep -c '| todo |' PARITY.md` prints 0.
- [ ] **Step 3: Commit.** Message: `docs: record the phase 4b follow-ups`
