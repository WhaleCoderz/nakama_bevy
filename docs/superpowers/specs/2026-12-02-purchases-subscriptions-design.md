# Phase 4b: purchases and subscriptions — design

- Status: approved by the maintainer on 2026-12-02.
- Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` (§2.1, §5.8 item 4b).
- Format and API precedent: `docs/superpowers/specs/2026-11-28-data-storage-leaderboards-tournaments-rpc-design.md` (phase 4 data half, merged at 518f800).
- Server facts come from `heroiclabs/nakama@v3.42.0` (`server/api_purchase.go`, `api_subscription.go`, `core_purchase.go`, `core_subscription.go`), `heroiclabs/nakama-common@v1.49.0` (`runtime/runtime.go`), the pinned protos and `proto/apigrpc.swagger.json`. Facts marked *confirm live* come from reading the source, and the live tests must pin them.

## 1. Intent

This phase closes the last 11 `todo` rows of `PARITY.md`: in-app purchase and subscription validation. These matter most for a mobile-focused crate. nakama-cpp implements none of them, so the behaviour reference is nakama-dotnet plus the server source.

The client never validates a receipt itself. It forwards the store's receipt to Nakama, and the server checks it against the store and records the result. The maintainer wants the project driven to completion, so this phase follows the established patterns and adds no new API shapes.

## 2. Scope: PARITY rows (11)

| Row | Route | Method | Returns |
|---|---|---|---|
| ValidatePurchaseApple | `POST /v2/iap/purchase/apple` | `validate_purchase_apple(session, receipt: &str, persist: Option<bool>)` | `api::ValidatePurchaseResponse` |
| ValidatePurchaseGoogle | `POST /v2/iap/purchase/google` | `validate_purchase_google(session, purchase: &str, persist)` | `api::ValidatePurchaseResponse` |
| ValidatePurchaseHuawei | `POST /v2/iap/purchase/huawei` | `validate_purchase_huawei(session, purchase: &str, signature: &str, persist)` | `api::ValidatePurchaseResponse` |
| ValidatePurchaseSamsung | `POST /v2/iap/purchase/samsung` | `validate_purchase_samsung(session, purchase_id: &str, persist)` | `api::ValidatePurchaseResponse` |
| ValidatePurchaseFacebookInstant | `POST /v2/iap/purchase/facebookinstant` | `validate_purchase_facebook_instant(session, signed_request: &str, persist)` | `api::ValidatePurchaseResponse` |
| ValidatePurchase | `POST /v2/iap/purchase/{provider}` | `validate_purchase(session, provider: &str, payload: pbjson_types::Struct, persist)` | `api::ValidateIapPurchaseResponse` |
| ValidateSubscriptionApple | `POST /v2/iap/subscription/apple` | `validate_subscription_apple(session, receipt: &str, persist)` | `api::ValidateSubscriptionResponse` |
| ValidateSubscriptionGoogle | `POST /v2/iap/subscription/google` | `validate_subscription_google(session, receipt: &str, persist)` | `api::ValidateSubscriptionResponse` |
| ValidateSubscription | `POST /v2/iap/subscription/{provider}` | `validate_subscription(session, provider: &str, payload: pbjson_types::Struct, persist)` | `api::ValidateIapSubscriptionResponse` |
| GetSubscription | `GET /v2/iap/subscription/{productId}` | `get_subscription(session, product_id: &str)` | `api::ValidatedSubscription` |
| ListSubscriptions | `POST /v2/iap/subscription` | `list_subscriptions(session, limit: Option<i32>, cursor: Option<&str>)` | `api::SubscriptionList` |

All 11 routes are `RouteAuth::Bearer` in `src/generated/routes.rs`, with constants named after the RPC (`VALIDATE_PURCHASE_APPLE`, `GET_SUBSCRIPTION`, ...). Out of scope: anything in `bevy_nakama` (the generic bridge already carries any client future), store notification webhooks (server-to-server), and mobile store SDK integration (phase 5 examples).

## 3. Constraints

- Everything in `AGENTS.md`: no Bevy in `nakama-client`, no per-endpoint Bevy code, full 3.42 proto fields, files under 800 lines (200-400 typical), functions under 50, test first, coverage at least 80%.
- **Never commit a real receipt, purchase token, signed request or store credential.** Test inputs are obviously fake strings.
- **Live tests never make the server call a real store.** They use only inputs the server rejects before any outbound request, or the fake provider of §5.5. Samsung has no configuration check in 3.42 (`core_purchase.go:504`): any non-empty `purchase_id` makes the server call Samsung, so its live test covers only the empty-input error.
- Receipts are user data, not secrets the crate owns, but they must not appear in logs either: request logging already records only the route and status (`client/request.rs`); keep it that way.

## 4. Approaches considered

**API shape.**
- *Chosen: one method per store, plus the two generic methods.* It mirrors the proto's separate RPCs and nakama-dotnet, and each store's body differs (Huawei needs a signature, Samsung a purchase id, Facebook Instant a signed request).
- *Rejected: one `validate_purchase(store, ...)` with a store enum.* The bodies differ per store, so one signature would need optional fields that are required for some stores and ignored by others.
- *Rejected: client-side wrapper types for the responses.* Every earlier phase returns the generated `api::` types; a wrapper here would be the only exception.

**Live testing.**
- *Chosen: a fake IAP provider registered in the test server* through `Initializer.RegisterIAPProvider` (nakama-common 1.49, used by Nakama 3.42). It drives the full flow without real receipts: validation, persistence, replay detection (`seen_before`), then listing and fetching the stored subscription.
- *Rejected: error paths only.* That would leave `list_subscriptions`, `get_subscription`, `persist` and `seen_before` unverified against the server.
- *Rejected: real store sandbox credentials.* They would be secrets in CI, and sandbox receipts must not be committed.

## 5. Design

### 5.1 Method conventions

Same as the data half: each method is `pub fn ...(&self, session: &Session, ...) -> impl Future<Output = Result<T, Error>> + Send + use<>`, goes through the bearer path with automatic refresh, and copies its arguments into owned request data. `persist` is `Option<bool>` because the proto field is a `BoolValue`; `None` means the server default, which is `true` (`api_purchase.go:58`). `list_subscriptions` has two optional fields, so it takes them positionally (the request-struct rule starts above three). `payload` uses `pbjson_types::Struct`, as the generic `Client::authenticate` does (`client/auth_social.rs`).

### 5.2 Files

- `crates/nakama-client/src/client/purchase.rs`: the six `validate_purchase*` methods.
- `crates/nakama-client/src/client/subscription.rs`: the three `validate_subscription*` methods, `get_subscription` and `list_subscriptions`.
- Live tests: `crates/nakama-client/tests/purchases.rs` and `tests/subscriptions.rs`.
- Test server: the fake provider in `tests/server/main.go` (or a new file in the same Go package if `main.go` would pass 800 lines).

### 5.3 Path segments

`provider` (generic validation) and `product_id` (`get_subscription`) go into the URL through `path_segment` (`client/request.rs`), so a `/`, `.` or `..` value fails with `Error::InvalidArgument` before any request. Product ids such as `com.example.monthly` contain dots and must pass. The live tests pin what 3.42 answers for an empty `provider` and an empty `product_id` (*confirm live*), and the rustdoc states it.

A generic `provider` named like a built-in store (`apple`, `google`, `huawei`, `samsung`, `facebookinstant`) shares its URL with the store-specific route. The live tests pin which handler answers (*confirm live*), and the rustdoc warns about it. The client does not reject those names unless the pinned behaviour is harmful.

### 5.4 `store` and `provider` in responses

For a runtime provider the server sets `store` to `StoreProvider(provider.Code())` and `provider` to the provider's name (`core_purchase.go:684-685`). `docs/follow-ups.md` (Phase 4b) notes that decoding maps an unknown enum value to variant 0, which is `APPLE_APP_STORE`. The rustdoc of the generic methods and of `get_subscription` / `list_subscriptions` tells callers to read `provider` for runtime providers and not to trust `store` there. The fake provider uses a code outside the `StoreProvider` enum, and a live test pins what `store` decodes to (*confirm live*). Once that is pinned, the Phase 4b item in `docs/follow-ups.md` is updated or removed.

### 5.5 Fake provider in the test server

- Name: `fakestore`. It is registered in `InitModule` with `initializer.RegisterIAPProvider`.
- `ValidatePurchase` returns one `IAPProviderPurchase` built from the payload's `transaction_id` and `product_id` (both required; a missing one returns an error the live tests pin), with `Environment` `SANDBOX` and `RawResponse` the payload re-encoded as JSON.
- `ValidateSubscription` returns one `IAPProviderSubscription` from the payload's `original_transaction_id`, `product_id` and `expiry_seconds` (seconds from now; a negative value gives an expired subscription), `Environment` `SANDBOX`.
- `HandleNotification` returns no updates. `NotificationEndpointId` and `Code` take any values the server accepts; `Code` must be outside the `StoreProvider` enum (§5.4).
- Each live test uses fresh random transaction ids and product ids, so parallel tests never share stored rows (the phase 4 data-half lesson from commit 518f800).

### 5.6 Tests

Unit tests (mock transport) for every method pin the method, path, bearer header, JSON body (field names in proto JSON form, `persist` omitted when `None`), the query, and response decoding. The live tests cover:
- per store: the empty-input `InvalidArgument` errors, and the no-credential `FailedPrecondition` errors where 3.42 checks credentials before any outbound call (Apple with a non-JWS receipt, Google, Huawei, Facebook Instant; *confirm live*);
- the generic methods with `fakestore`: a validated purchase and subscription with the expected fields, `seen_before` false then true on a second validation with `persist` `None`, no replay record with `Some(false)`, and an unknown provider name (`IAP provider not found`);
- `list_subscriptions` returning the user's fake subscriptions, its limit bounds (the 3.42 handler enforces 1-100 but its error text says 1000; *confirm live* and note it in `docs/follow-ups.md` as an upstream text issue), and a cursor round trip when more than `limit` rows exist;
- `get_subscription` for a stored product id, and `NotFound` for an unknown one.

### 5.7 Definition of done

The 11 rows move to `done` in `PARITY.md` with their method and test names, `cargo xtask parity` passes with zero `todo` rows, and every `AGENTS.md` command passes.

## 6. Left to the builder

- The exact rustdoc wording, the Go code of the fake provider, and the values of `NotificationEndpointId` and `Code`.
- How the live tests are split between the two files, as long as each stays under 800 lines.
- Whether a shared helper builds the per-store validate requests, if it removes real repetition.
