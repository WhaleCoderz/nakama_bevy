# Foundation, Login & Session Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver phases 1–2 of the design: a working Cargo workspace with harness and CI, generated Nakama protocol types, a Bevy-free async core (`nakama-client`) covering every login/session/account endpoint, and a thin Bevy plugin (`bevy_nakama`) with a desktop example. Together they validate approach A end to end.

**Architecture:** `nakama-client` holds all Nakama logic. It sends REST calls through an `HttpTransport` trait (default: `reqwest` + rustls/ring/webpki-roots) on a tokio runtime it owns or borrows. Every public method returns a `'static + Send` future, so the future runs on any executor. `bevy_nakama` spawns those futures on Bevy's `IoTaskPool`, polls them without blocking, and delivers each result as an entity-targeted event on the entity that started it.

**Tech Stack:** Rust 2024, tokio 1, reqwest 0.13 (`rustls-no-provider`), rustls 0.23 (ring), webpki-roots 1, prost/prost-build 0.14, pbjson/pbjson-build/pbjson-types 0.9, protox 0.10, thiserror 2, tracing 0.1, serde/serde_json, base64 0.23, url 2, Bevy 0.20; dev: wiremock 0.6, futures 0.3. CI: GitHub Actions, Docker Compose (Nakama 3.42.0 + Postgres 18), cargo-deny, cargo-llvm-cov, cargo-ndk.

**Spec:** `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`

**Later plans (not in this one):** realtime, including heartbeat, the realtime Bevy messages and mobile suspend/resume (phase 3); social & data (phase 4); purchases & subscriptions (phase 4b); mobile examples, docs and release, including `release-plz`, `CHANGELOG.md` and the `cargo-semver-checks` gate that starts at the first published version (phase 5).

**Local prerequisites:**
- Docker with Compose v2.
- `cargo install --locked cargo-deny cargo-llvm-cov`. Ask the author before installing.
- Mobile build checks run only in CI: this machine's Rust comes from Arch's `rust` package, which has no `rustup` and no cross targets.

## Global Constraints

- All public artifacts are in English: code, comments, docs, commits, PR/issue text.
- `edition = "2024"`, `rust-version = "1.97.1"` (Bevy 0.20.1's MSRV), `license = "MIT OR Apache-2.0"`.
- `nakama-client` must not depend on Bevy. `bevy_nakama` must contain no per-endpoint code.
- Bevy `0.20` with `default-features = false`. Target Nakama server `3.42.0`. Protos come from `heroiclabs/nakama-common` `v1.49.0`, the REST swagger from `heroiclabs/nakama` `v3.42.0`.
- TLS uses rustls `0.23` with the `ring` provider and `webpki-roots`. The `aws-lc-rs` and `aws-lc-sys` crates are banned with default features. reqwest is used with `default-features = false`. rustls must match the major version reqwest uses, because `use_preconfigured_tls` downcasts the config.
- Method parameters follow the full 3.42 proto fields (spec §2.1).
- Generated files in `crates/nakama-client/src/generated/` are never hand-edited. Regenerate them with `cargo xtask codegen`.
- Files are 200–400 lines typical, 800 max. Functions stay under 50 lines. No `unsafe`.
- Test coverage is at least 80% of lines, excluding `src/generated/` and `xtask/`.
- Conventional commits: `feat|fix|refactor|docs|test|chore|perf|ci: <description>`.
- Tokens never appear in `Debug` output or logs. No real credentials or store receipts are ever committed.
- Never publish to crates.io or push to a remote without the author's explicit go-ahead.
- Config defaults: `server_key "defaultkey"`, `host "127.0.0.1"`, `port 7350`, `use_ssl false`, `timeout 10 s`, `auto_refresh true`, `auto_refresh_threshold 15 s`. These values are the plan's calls. The spec only requires that the threshold not refresh on every call with 60 s tokens.

## Review Focus

1. **Device clock behind the server.** The server returns 401 for a token the client thinks is valid. The client refreshes once, retries once, and never loops. Covered by a test in Task 7.
2. **Usernames/ids with spaces, non-ASCII, `&` or `=`.** Query strings are percent-encoded, and the server receives the exact value. Covered by a test in Task 6.
3. **Running futures off tokio, and dropping the client while a request is in flight.** Covers `futures::executor::block_on`, Bevy's `IoTaskPool` and dropping a `Client`/app mid-request: no "no reactor running" panic and no runtime-drop panic. Covered by tests in Task 6.
4. **Server down or slow.** The caller gets `Error::Transport` or `Error::Timeout` within the configured timeout, and a Bevy frame is never blocked while waiting. Covered by tests in Task 4 and Task 8.
5. **Concurrent calls near token expiry.** Exactly one refresh request is sent, and every caller then uses the new token. Covered by a test in Task 7.

---

## File Structure

```
Cargo.toml                      workspace: members, shared package fields, deps, lints
.cargo/config.toml              `cargo xtask` alias
rustfmt.toml, deny.toml, .gitignore
LICENSE-MIT, LICENSE-APACHE, NOTICE
README.md, CONTRIBUTING.md, CODE_OF_CONDUCT.md, SECURITY.md
AGENTS.md, CLAUDE.md, PARITY.md
.github/workflows/ci.yml
.github/ISSUE_TEMPLATE/{bug_report.yml,feature_request.yml,config.yml}
.github/pull_request_template.md
.claude/skills/port-nakama-method/SKILL.md
proto/api/api.proto, proto/rtapi/realtime.proto, proto/apigrpc.swagger.json, proto/VERSIONS.md
tests/server/{docker-compose.yml,Dockerfile,go.mod,main.go,README.md}
xtask/src/{main.rs,codegen.rs,routes_gen.rs,parity.rs,commits.rs,itest.rs}
crates/nakama-client/
  src/lib.rs                    crate docs + re-exports
  src/api.rs, src/realtime.rs   include! generated prost + pbjson code
  src/generated/                @generated: nakama.api.rs, nakama.api.serde.rs,
                                nakama.realtime.rs, nakama.realtime.serde.rs, routes.rs
  src/routes.rs                 Route, RouteAuth + include!(generated/routes.rs)
  src/error.rs                  Error, GrpcCode
  src/config.rs                 ClientConfig + default constants
  src/tls.rs                    rustls ClientConfig (bundled roots / platform verifier)
  src/transport/mod.rs          HttpTransport trait, HttpRequest/HttpResponse/HttpMethod
  src/transport/reqwest.rs      ReqwestTransport
  src/testing.rs                FakeHttpTransport, fake_jwt, json_response (feature test-util)
  src/runtime.rs                owned-or-borrowed tokio runtime
  src/session.rs                Session, SessionData, JWT claims parsing
  src/client/mod.rs             Client, constructors, session_refreshed()
  src/client/request.rs         request pipeline (url, query, auth header, send, decode, errors)
  src/client/refresh.rs         auto-refresh + single-flight + 401 retry
  src/client/auth.rs            AuthOptions, GameCenterCredentials, authenticate_*
  src/client/link.rs            link_* / unlink_*
  src/client/account.rs         healthcheck, session_refresh/logout, account, users
  tests/common/mod.rs           integration helpers
  tests/{session.rs,auth.rs,link.rs,account.rs,tls.rs}
crates/bevy_nakama/
  src/lib.rs                    NakamaPlugin, prelude
  src/resource.rs               Nakama resource
  src/task.rs                   NakamaCommandsExt, NakamaTaskDone<T>, polling system
  src/session_events.rs         SessionRefreshed message + forwarding system
  tests/plugin.rs
  examples/login.rs
```

---

### Task 1: Workspace skeleton and base CI

**Files:**
- Create: `Cargo.toml`, `.cargo/config.toml`, `rustfmt.toml`, `.gitignore`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `README.md`, `crates/nakama-client/{Cargo.toml,src/lib.rs}`, `crates/bevy_nakama/{Cargo.toml,src/lib.rs}`, `xtask/{Cargo.toml,src/main.rs}`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces: the workspace dependency table that every later task adds to; the `cargo xtask <subcommand>` entry point (a `match` on `std::env::args().nth(1)` that prints usage for unknown subcommands); CI jobs `fmt`, `clippy`, `test`, `docs`.

- [ ] **Step 1: Write the workspace manifest.** `[workspace] members = ["crates/*", "xtask"]`, `resolver = "3"`. `[workspace.package]` holds `edition`, `rust-version` and `license` from Global Constraints. `[workspace.lints.rust]`: `unsafe_code = "forbid"`, `missing_docs = "warn"`. `[workspace.lints.clippy]`: `all = { level = "warn", priority = -1 }`. Member crates use `lints.workspace = true`. `xtask` has `publish = false`. `.cargo/config.toml`: `[alias] xtask = "run --package xtask --"`.
- [ ] **Step 2: Write the crate stubs.** `nakama-client/src/lib.rs` gets crate-level docs stating that this is an **unofficial** community client for Nakama ("Nakama" is a trademark of Heroic Labs). `bevy_nakama` depends on `nakama-client` (path + version `0.1.0`) and on `bevy = { version = "0.20", default-features = false, features = ["std", "async_executor", "multi_threaded", "bevy_log"] }`.
- [ ] **Step 3: Write the license files.** `LICENSE-MIT` and `LICENSE-APACHE` are the standard texts. `NOTICE` credits Heroic Labs: ported behavior from `heroiclabs/nakama-cpp`, `.proto` files from `heroiclabs/nakama-common`, and the swagger from `heroiclabs/nakama`, all Apache-2.0. The README skeleton has the title, the unofficial disclaimer and a "work in progress" note.
- [ ] **Step 4: Write `.github/workflows/ci.yml`.** Trigger on `push` to `main` and on `pull_request`. Jobs: `fmt` (`cargo fmt --all --check`), `clippy` (`cargo clippy --workspace --all-targets -- -D warnings`), `test` (`cargo test --workspace`), `docs` (`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`). Use `dtolnay/rust-toolchain@stable` and `Swatinem/rust-cache@v2`.
- [ ] **Step 5: Verify.** Run `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo xtask`. Expected: all succeed, and `cargo xtask` prints the usage text.
- [ ] **Step 6: Commit.** `chore: scaffold workspace, licenses and base CI`

---

### Task 2: Vendored protos, codegen and route table

**Files:**
- Create: `proto/api/api.proto`, `proto/rtapi/realtime.proto` (from nakama-common `v1.49.0`), `proto/apigrpc.swagger.json` (from nakama `v3.42.0`), `proto/VERSIONS.md` (source URLs, tags and the download date)
- Create: `xtask/src/codegen.rs`, `xtask/src/routes_gen.rs`, `crates/nakama-client/src/{api.rs,realtime.rs,routes.rs}`, `crates/nakama-client/src/generated/*` (generated)
- Create: `crates/nakama-client/src/transport/mod.rs` (only `HttpMethod` for now)
- Modify: `crates/nakama-client/Cargo.toml`, `crates/nakama-client/src/lib.rs`, `xtask/src/main.rs`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces: `nakama_client::api::*` (all `nakama.api` messages, serde via pbjson using proto field names) and `nakama_client::realtime::*`. Also `pub use pbjson_types;` at the crate root, so users can build `Struct`/`Timestamp` values.
- Produces: `pub enum HttpMethod { Get, Post, Put, Delete }` in `transport/mod.rs` (`Debug, Clone, Copy, PartialEq, Eq`).
- Produces: `pub(crate) struct Route { pub name: &'static str, pub method: HttpMethod, pub path: &'static str, pub auth: RouteAuth }`, `pub(crate) enum RouteAuth { None, Basic, Bearer }`, one `pub(crate) const <SCREAMING_SNAKE>: Route` per swagger operation (93), and `pub(crate) const ALL: &[Route]`. All of these live in `crate::routes`.

- [ ] **Step 1: Write the failing tests in `crates/nakama-client/src/routes.rs` (`#[cfg(test)]`) and `src/api.rs`.**

```rust
#[test] fn route_table_has_every_operation() { assert_eq!(ALL.len(), 93); }
#[test] fn authenticate_device_route() {
    assert_eq!(AUTHENTICATE_DEVICE.path, "/v2/account/authenticate/device");
    assert_eq!(AUTHENTICATE_DEVICE.method, HttpMethod::Post);
    assert_eq!(AUTHENTICATE_DEVICE.auth, RouteAuth::Basic);
}
#[test] fn healthcheck_needs_no_auth() { assert_eq!(HEALTHCHECK.auth, RouteAuth::None); }
#[test] fn get_account_uses_bearer() { assert_eq!(GET_ACCOUNT.auth, RouteAuth::Bearer); }
// api.rs
#[test] fn session_json_uses_proto_field_names() {
    let s: Session = serde_json::from_str(r#"{"created":true,"token":"t","refresh_token":"r"}"#).unwrap();
    assert_eq!((s.created, s.token.as_str(), s.refresh_token.as_str()), (true, "t", "r"));
}
#[test] fn int64_accepts_string_and_enum_accepts_number() {
    let g: AccountGameCenter = serde_json::from_str(r#"{"timestamp_seconds":"5"}"#).unwrap();
    assert_eq!(g.timestamp_seconds, 5);
    let p: ValidatedPurchase = serde_json::from_str(r#"{"store":1}"#).unwrap(); // server sends enum numbers
    assert_eq!(p.store, StoreProvider::GooglePlayStore as i32);
}
#[test] fn default_fields_are_omitted() {
    let v = serde_json::to_value(AccountDevice { id: "d".into(), ..Default::default() }).unwrap();
    assert_eq!(v, serde_json::json!({"id": "d"}));
}
```

- [ ] **Step 2: Run** `cargo test -p nakama-client`. Expected: compile FAIL (modules missing).
- [ ] **Step 3: Implement `cargo xtask codegen` in `xtask/src/codegen.rs`.**
  - `protox::compile(["api/api.proto", "rtapi/realtime.proto"], ["proto"])` produces the descriptor set.
  - `prost_build::Config::new()` with `.extern_path(".google.protobuf", "::pbjson_types")` and `.compile_fds(..)` into `crates/nakama-client/src/generated/`.
  - `pbjson_build::Builder::new().register_descriptors(..)?.preserve_proto_field_names().build(&[".nakama"])` writes into the same directory.
  - Run `rustfmt --edition 2024` on every output file.
  - Prepend `// @generated by cargo xtask codegen — do not edit.` to each file.
- [ ] **Step 4: Implement route generation in `xtask/src/routes_gen.rs`.** It reads the swagger and emits one const per `(path, method)`.
  - The name is the `operationId` without `Nakama_`. The const name comes from `fn to_screaming_snake(&str) -> String`, which gets its own unit test: `"AuthenticateGameCenter"` → `"AUTHENTICATE_GAME_CENTER"`, `"RpcFunc2"` → `"RPC_FUNC2"`.
  - `auth` is `Basic` when `security == [{"BasicAuth": []}]`. It is `None` for `Healthcheck`: the server exempts it (`server/api.go`, "Healthcheck has no security"). Everything else is `Bearer`.
  - Output is sorted by name, with `ALL` listing every const. The generated include sits under `#[allow(dead_code)]`.
- [ ] **Step 5: Write `src/api.rs` / `src/realtime.rs`.** Each is a module wrapping `include!` of the generated `.rs` and `.serde.rs` files, with `#![allow(missing_docs, clippy::all)]`. `realtime` resolves `super::api`.
- [ ] **Step 6: Run** `cargo xtask codegen && cargo test -p nakama-client`. Expected: PASS.
- [ ] **Step 7: Add a CI job `codegen`** that runs `cargo xtask codegen && git diff --exit-code`.
- [ ] **Step 8: Commit.** `feat: generate Nakama 3.42 protocol types and REST route table`

---

### Task 3: Nakama test server in Docker

**Files:**
- Create: `tests/server/{docker-compose.yml,Dockerfile,go.mod,main.go,README.md}`, `xtask/src/itest.rs`
- Modify: `xtask/src/main.rs`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces: a Nakama server at `127.0.0.1:7350` (server key `defaultkey`) with nakama-cpp's test runtime module. It registers `test_match` and the RPCs `clientrpc.rpc`, `clientrpc.rpc_error`, `clientrpc.rpc_get`, `clientrpc.send_notification`, `clientrpc.create_authoritative_match`, `clientrpc.create_tournament`, `clientrpc.delete_tournament` and the rest found in `main.go`.
- Produces: `cargo xtask itest [-- <cargo test args>]`. It runs `docker compose -f tests/server/docker-compose.yml up -d --build --wait`, then `cargo test --workspace -- --ignored <args>`, then `docker compose ... down -v` (always, even on failure). It exits with the test exit code.
- Convention for later tasks: every test that needs the server is `#[ignore = "needs Nakama server: cargo xtask itest"]`.

- [ ] **Step 1: Copy nakama-cpp's `integrationtests/server/`** (`docker-compose.yml`, `Dockerfile`, `go.mod`, `main.go`) and make these changes:
  - `NAKAMA_VERSION` becomes `3.42.0`, in both the compose `image`/`args` and the Dockerfile.
  - `go.mod` changes `go` to `1.27.3` and requires `github.com/heroiclabs/nakama-common v1.49.0`. The plugin builder rejects mismatches.
  - Image name: `nakama-bevy-test-server:3.42.0`.
  - Keep the cpp server flags: `--session.token_expiry_sec 7200 --socket.max_message_size_bytes 4194304 --socket.outgoing_queue_size 2048`.
  - Add an Apache-2.0 attribution header to `main.go`, naming nakama-cpp as the source.
  - `README.md` explains how to start the server and run tests.
- [ ] **Step 2: Implement `xtask/src/itest.rs`** as described in Interfaces.
- [ ] **Step 3: Verify.** Run `docker compose -f tests/server/docker-compose.yml up -d --build --wait && curl -sf http://127.0.0.1:7350/healthcheck; docker compose -f tests/server/docker-compose.yml down -v`. Expected: `{}` printed, exit 0.
- [ ] **Step 4: Add a CI job `integration`** on ubuntu: `cargo xtask itest`.
- [ ] **Step 5: Commit.** `test: add Nakama 3.42 test server adapted from nakama-cpp`

---

### Task 4: Errors, HTTP transport and TLS

**Files:**
- Create: `crates/nakama-client/src/{error.rs,tls.rs,transport/reqwest.rs,testing.rs}`, `crates/nakama-client/tests/tls.rs`, `deny.toml`
- Modify: `crates/nakama-client/src/transport/mod.rs`, `src/lib.rs`, `Cargo.toml`s, `.github/workflows/ci.yml`

**Interfaces:**
- Produces in `error.rs` (`#[non_exhaustive]`, `thiserror`, `Send + Sync + 'static`):

```rust
pub enum Error {
    Api { status: u16, code: GrpcCode, message: String }, // server replied with a non-2xx
    Transport(String),      // connect/DNS/TLS/IO failure
    Timeout,                // exceeded ClientConfig::timeout
    InvalidToken(String),   // JWT could not be parsed
    SessionExpired,         // refresh token expired; game must re-authenticate
    Decode(String),         // response body did not match the expected type
    Internal(String),       // e.g. task join failure
}
pub enum GrpcCode { Ok, Cancelled, Unknown, InvalidArgument, DeadlineExceeded, NotFound,
    AlreadyExists, PermissionDenied, ResourceExhausted, FailedPrecondition, Aborted,
    OutOfRange, Unimplemented, Internal, Unavailable, DataLoss, Unauthenticated }
impl GrpcCode { pub fn from_i32(code: i32) -> GrpcCode } // standard gRPC numbering 0..=16; unknown → Unknown
```

- Produces in `transport/mod.rs`:

```rust
pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send + 'static>>;
pub trait HttpTransport: Send + Sync + 'static {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>>;
}
#[derive(Debug, Clone)] pub struct HttpRequest { pub method: HttpMethod, pub url: String,
    pub headers: Vec<(String, String)>, pub body: Option<Vec<u8>>, pub timeout: Duration }
#[derive(Debug, Clone)] pub struct HttpResponse { pub status: u16, pub body: Vec<u8> }
```

- Produces: `pub struct ReqwestTransport` with `pub fn new(tls: rustls::ClientConfig) -> Result<Self, Error>` (`reqwest::Client::builder().use_preconfigured_tls(tls)`), implementing `HttpTransport`. Timeouts map to `Error::Timeout`; all other reqwest errors map to `Error::Transport`. Non-2xx statuses are **not** errors at this layer.
- Produces in `tls.rs`: `pub(crate) fn client_config() -> Result<rustls::ClientConfig, Error>` and `pub(crate) fn root_store() -> rustls::RootCertStore`.
  - Default build: `ClientConfig::builder_with_provider(ring::default_provider())`, safe default protocol versions, `webpki_roots::TLS_SERVER_ROOTS`, no client auth.
  - With feature `platform-verifier`: the same builder, but with `rustls-platform-verifier`'s verifier instead of the root store.
- Produces in `testing.rs` (behind `#[cfg(any(test, feature = "test-util"))]`, exported as `nakama_client::testing`):
  - `FakeHttpTransport::new(handler: impl Fn(&HttpRequest) -> HttpResponse + Send + Sync + 'static) -> Arc<FakeHttpTransport>`
  - `FakeHttpTransport::with_delay(self: Arc<Self>, delay: Duration) -> Arc<Self>`
  - `FakeHttpTransport::requests(&self) -> Vec<HttpRequest>`
  - `json_response(status: u16, body: serde_json::Value) -> HttpResponse`
  - `fake_jwt(user_id: &str, username: &str, exp_unix: i64, vars: &[(&str, &str)]) -> String` (unsigned header.payload.signature with claims `uid`, `usn`, `exp`, `vrs`)
- Features in `nakama-client`: `default = []`, `platform-verifier = ["dep:rustls-platform-verifier"]`, `test-util = []`.

- [ ] **Step 1: Write the failing tests** (unit tests in each module, wiremock as a dev-dependency):
  - `grpc_code_from_i32`: `from_i32(16) == Unauthenticated`, `from_i32(5) == NotFound`, `from_i32(99) == Unknown`.
  - `root_store_is_populated`: `root_store().len() > 100`.
  - `reqwest_transport_returns_status_and_body`: wiremock POST `/x` returns 418 with body `b"hi"`. Assert `HttpResponse { status: 418, body: b"hi" }`, and that the request header `x-test: 1` and the body reached the mock.
  - `reqwest_transport_times_out`: mock delay of 2 s with a request timeout of 100 ms. Assert `matches!(err, Error::Timeout)` and that it finished in under 1 s.
  - `reqwest_transport_connection_refused`: URL `http://127.0.0.1:1/`. Assert `matches!(err, Error::Transport(_))`.
  - `tests/tls.rs::https_with_bundled_roots` (`#[ignore = "needs network"]`): GET `https://example.com` returns a 2xx.
- [ ] **Step 2: Run** `cargo test -p nakama-client`. Expected: compile FAIL.
- [ ] **Step 3: Implement** the error, transport, reqwest-transport, tls and testing items as specified in Interfaces.
- [ ] **Step 4: Run** `cargo test -p nakama-client && cargo test -p nakama-client -- --ignored https_with_bundled_roots`. Expected: PASS.
- [ ] **Step 5: Write `deny.toml`.**
  - Allow-list licenses: MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2/3-Clause, ISC, Unicode-3.0, Zlib, MPL-2.0, CDLA-Permissive-2.0 (webpki-roots), plus whatever `cargo deny check licenses` proves necessary for current deps.
  - `bans.deny = [{ crate = "aws-lc-rs" }, { crate = "aws-lc-sys" }]`.
  - `advisories` and `sources` use their defaults.
- [ ] **Step 6: Run** `cargo deny check && cargo check -p nakama-client --features platform-verifier`. Expected: both succeed, and `cargo tree -p nakama-client -i aws-lc-sys` reports that the package is not found.
- [ ] **Step 7: Add CI jobs.**
  - `deny`: `EmbarkStudios/cargo-deny-action@v2`.
  - `mobile-android` (ubuntu, uses the preinstalled NDK via `$ANDROID_NDK_LATEST_HOME`): `rustup target add aarch64-linux-android && cargo install --locked cargo-ndk && cargo ndk -t arm64-v8a build -p nakama-client -p bevy_nakama`.
  - `mobile-ios` (`macos-latest`): `rustup target add aarch64-apple-ios && cargo build --target aarch64-apple-ios -p nakama-client -p bevy_nakama`.
- [ ] **Step 8: Commit.** `feat: add typed errors, HTTP transport and bundled-roots TLS`
- [ ] **Step 9: Verify the mobile jobs on CI.** This requires pushing the branch, so ask the author first. Expected: `mobile-android` and `mobile-ios` are green. If either fails because of `ring`, fix it before Task 5.

---

### Task 5: Session

**Files:**
- Create: `crates/nakama-client/src/session.rs`, `crates/nakama-client/tests/session.rs`
- Modify: `crates/nakama-client/src/lib.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Clone)] pub struct Session { /* Arc<{ data: RwLock<Arc<SessionData>>, refresh_lock: tokio::sync::Mutex<()> }> */ }
#[derive(Clone, PartialEq)] pub struct SessionData {
    pub token: String, pub refresh_token: String, pub created: bool,
    pub user_id: String, pub username: String, pub vars: HashMap<String, String>,
    pub expires_at: i64,                 // unix seconds, JWT `exp`
    pub refresh_expires_at: Option<i64>, // None when refresh token is empty
}
impl Session {
    pub fn restore(token: &str, refresh_token: &str) -> Result<Session, Error>; // created = false
    pub(crate) fn from_api(s: api::Session) -> Result<Session, Error>;
    pub fn data(&self) -> Arc<SessionData>;
    pub fn token(&self) -> String; pub fn refresh_token(&self) -> String;
    pub fn user_id(&self) -> String; pub fn username(&self) -> String;
    pub fn created(&self) -> bool; pub fn vars(&self) -> HashMap<String, String>;
    pub fn is_expired(&self) -> bool; pub fn is_expired_at(&self, unix_secs: i64) -> bool;
    pub fn is_refresh_expired(&self) -> bool; pub fn is_refresh_expired_at(&self, unix_secs: i64) -> bool;
    pub(crate) fn expires_within(&self, window: Duration, now_unix: i64) -> bool;
    pub(crate) fn replace(&self, data: SessionData); // swaps in a new immutable snapshot
    pub(crate) fn refresh_lock(&self) -> &tokio::sync::Mutex<()>;
}
```

- `Debug` for `Session` and `SessionData` is implemented by hand. It prints `user_id`, `username` and expiry, and replaces tokens with `"<redacted>"`.
- JWT claims follow nakama-cpp's `DefaultSession`: `exp` (seconds), `uid`, `usn`, `vrs`. Non-string `vrs` values are skipped with `tracing::warn!`. Payload base64url is decoded whether or not it has padding.

- [ ] **Step 1: Write the failing tests in `tests/session.rs`** (they use `testing::fake_jwt`, so add `nakama-client = { path = ".", features = ["test-util"] }` under dev-dependencies):
  - `restore_parses_claims`: `user_id == "u1"`, `username == "bob"`, `vars["k"] == "v"`, `created == false`, `expires_at == exp`.
  - `expiry_checks`: with exp = 1000, `is_expired_at(999) == false` and `is_expired_at(1000) == true`. With exp = now + 10, `expires_within(15 s, now) == true`. With exp = now + 3600, it is `false`.
  - `refresh_expiry_none_when_empty`: `restore(tok, "")` has `refresh_expires_at == None` and `is_refresh_expired() == false`.
  - `malformed_token_is_error`: `restore("not-a-jwt", "")` gives `Err(Error::InvalidToken(_))`. A payload that is not JSON also errors, and neither case panics.
  - `non_string_vars_are_skipped`: payload `vrs: {"a":"x","b":1}` gives vars of exactly `{"a":"x"}`.
  - `debug_redacts_tokens`: `!format!("{session:?}").contains(&token)` and the same for `refresh_token`.
  - `replace_is_visible_to_clones`: clone the handle, call `replace` on the original, and the clone sees the new `user_id`.
- [ ] **Step 2: Run** `cargo test -p nakama-client --test session`. Expected: FAIL.
- [ ] **Step 3: Implement** `session.rs` per Interfaces.
- [ ] **Step 4: Run** the same command. Expected: PASS.
- [ ] **Step 5: Commit.** `feat: add Session with JWT parsing and redacted Debug`

---

### Task 6: Client core and first endpoints

**Files:**
- Create: `crates/nakama-client/src/{config.rs,runtime.rs}`, `src/client/{mod.rs,request.rs,auth.rs,account.rs}`, `tests/common/mod.rs`, `tests/auth.rs`, `tests/account.rs`
- Modify: `crates/nakama-client/src/lib.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone)] pub struct ClientConfig {
    pub server_key: String, pub host: String, pub port: u16, pub use_ssl: bool,
    pub timeout: Duration, pub auto_refresh: bool, pub auto_refresh_threshold: Duration,
}   // Default = Global Constraints defaults; pub const DEFAULT_* for each
#[derive(Clone)] pub struct Client { /* Arc<inner>, runtime */ }
impl Client {
    pub fn new(config: ClientConfig) -> Result<Client, Error>;          // ReqwestTransport + tls::client_config()
    pub fn with_transport(config: ClientConfig, transport: Arc<dyn HttpTransport>) -> Client;
    pub fn config(&self) -> &ClientConfig;
    pub fn session_refreshed(&self) -> tokio::sync::broadcast::Receiver<Session>; // capacity 16
}
#[derive(Debug, Clone)] pub struct AuthOptions { pub create: bool, pub username: Option<String>, pub vars: HashMap<String, String> }
// Default: create = true, username = None, vars = empty
```

- **Rule for every public endpoint method in this and later plans:**
  - Signature shape: `pub fn name(&self, ...) -> impl Future<Output = Result<T, Error>> + Send + use<>`.
  - Arguments are converted to owned values before the `async move`, so the future is `'static`.
  - The body runs inside `self.runtime.spawn(..)`, so it works on any executor.
  - `&Session` parameters are cloned handles.
- Endpoints in this task (`R::` means `routes::`):

| Method | Route | Request | Returns |
|---|---|---|---|
| `healthcheck()` | `R::HEALTHCHECK` | — | `()` |
| `authenticate_device(id: &str, opts: AuthOptions)` | `R::AUTHENTICATE_DEVICE` | body `api::AccountDevice{id, vars}`; query `create`, `username` (only if Some) | `Session` |
| `authenticate_email(email: &str, password: &str, opts)` | `R::AUTHENTICATE_EMAIL` | body `AccountEmail{email,password,vars}` + same query | `Session` |
| `authenticate_custom(id: &str, opts)` | `R::AUTHENTICATE_CUSTOM` | body `AccountCustom{id,vars}` + same query | `Session` |
| `session_refresh(session: &Session, vars: HashMap<String,String>)` | `R::SESSION_REFRESH` (Basic) | body `SessionRefreshRequest{token: refresh_token, vars}` | `Session`: the same handle, updated with `replace`; also broadcast on `session_refreshed` |
| `session_logout(session: &Session)` | `R::SESSION_LOGOUT` | body `SessionLogoutRequest{token, refresh_token}` | `()` |
| `get_account(session: &Session)` | `R::GET_ACCOUNT` | — | `api::Account` |

- `request.rs` produces `pub(crate) async fn call<B: Serialize, T: DeserializeOwned>(inner: &Inner, route: &Route, query: &[(&str, String)], body: Option<&B>, bearer: Option<&str>) -> Result<T, Error>` plus a unit-returning variant.
  - URL: `{http|https}://{host}:{port}{path}`, query added with `url::Url::query_pairs_mut().append_pair` (percent-encoded). Repeated keys are allowed and are needed for arrays later.
  - Auth header: `Basic base64("{server_key}:")` for `RouteAuth::Basic`, `Bearer {token}` for `Bearer`, none for `None`.
  - Body: `Content-Type: application/json` with the pbjson-serialized body.
  - Response 2xx decodes the body as `T`. Otherwise it parses `{"code": i32, "message": String}` into `Error::Api { status, code: GrpcCode::from_i32(code), message }`. If the error body can't be parsed, it is `code: Unknown` with the raw body as the message.
  - Tracing logs route name and status only, never headers or bodies.
- `runtime.rs`: use `tokio::runtime::Handle::try_current()` when available. Otherwise own a multi-thread runtime with 1 worker thread, named `nakama-client`, `enable_all`. The owned runtime sits in a wrapper whose `Drop` calls `shutdown_background()`. `pub(crate) fn spawn<F: Future + Send + 'static>(&self, f: F) -> impl Future<Output = Result<F::Output, Error>>`, where a `JoinError` becomes `Error::Internal`.
- `tests/common/mod.rs` produces:
  - `pub fn client() -> Client`, using `NAKAMA_HOST` (default `127.0.0.1`) and `NAKAMA_PORT` (default `7350`) with `defaultkey`.
  - `pub fn unique(prefix: &str) -> String`, unique per call (time + atomic counter) and at least 10 chars, because Nakama requires device ids of 10–128 chars and custom ids of 6–128.
  - `pub async fn device_session(client: &Client) -> Session`.

- [ ] **Step 1: Write the failing unit tests** in `src/client/` (`#[cfg(test)]`, using `FakeHttpTransport`):
  - `authenticate_device_builds_request`:
    - The recorded request has method `Post`.
    - Its URL parses to path `/v2/account/authenticate/device` with query `create=true` and `username=bob`.
    - Header `Authorization: Basic ZGVmYXVsdGtleTo=`.
    - JSON body `{"id":"device-0001"}`.
    - The returned session's `user_id` comes from the fake JWT.
  - `username_is_percent_encoded`: username `"joão silva&x=1"` round-trips. Parsing the recorded URL's query gives exactly that value, and there is no extra `x` key.
  - `bearer_header_on_get_account`: `Authorization: Bearer <token>`.
  - `api_error_is_typed`: fake returns 401 `{"code":16,"message":"Auth token invalid"}`. Assert `Error::Api { status: 401, code: GrpcCode::Unauthenticated, message }` with `message == "Auth token invalid"`.
  - `unparseable_error_body`: fake returns 500 `b"oops"`. Assert `Error::Api { status: 500, code: GrpcCode::Unknown, message: "oops" }`.
  - `works_without_tokio`: a plain `#[test]` with no tokio runtime runs `futures::executor::block_on(client.healthcheck())` and gets `Ok(())`.
  - `drop_client_with_request_in_flight`: plain `#[test]`, fake transport `with_delay(500 ms)`. Start `authenticate_device` on `std::thread`, drop the `Client` on the main thread, and join the thread. There must be no panic, and the future resolves to `Ok` or `Err(Error::Internal)`.
  - `session_refresh_updates_handle_and_broadcasts`: after the refresh, `session.token()` equals the new token, and `client.session_refreshed().try_recv()` returns that session.
- [ ] **Step 2: Write the failing integration tests** (`#[ignore = "needs Nakama server: cargo xtask itest"]`, `#[tokio::test]`):
  - `tests/auth.rs`:
    - `healthcheck_ok`.
    - `device_auth_creates_account`: `created == true`, `user_id` is non-empty, and authenticating the same id again gives `created == false` with the same `user_id`.
    - `email_auth`: password `"password-1234"`.
    - `custom_auth`.
    - `create_false_unknown_device_is_not_found`: `Error::Api { code: NotFound, .. }`.
    - `wrong_server_key_is_unauthenticated`: `Error::Api { status: 401, .. }`.
    - `username_roundtrip_non_ascii`: auth with username `unique("joão")` and assert `get_account(...).user.username` matches.
  - `tests/account.rs`:
    - `get_account_has_device`: `account.devices[0].id == id`.
    - `refresh_returns_new_token`.
    - `logout_invalidates_refresh`: after logout, `session_refresh` gives `Err(Error::Api { .. })`.
- [ ] **Step 3: Run** `cargo test -p nakama-client`. Expected: FAIL.
- [ ] **Step 4: Implement** `config.rs`, `runtime.rs`, `client/mod.rs`, `client/request.rs`, `client/auth.rs` (the three authenticate methods and `AuthOptions`) and `client/account.rs` (healthcheck, session_refresh, session_logout, get_account) per Interfaces.
- [ ] **Step 5: Run** `cargo test -p nakama-client && cargo xtask itest`. Expected: PASS. If a JSON detail disagrees with the live server (field names, enums, int64), fix the codegen options in Task 2's xtask, not by hand.
- [ ] **Step 6: Commit.** `feat: add Client with device/email/custom auth, refresh, logout and account`

---

### Task 7: Automatic session refresh

**Files:**
- Create: `crates/nakama-client/src/client/refresh.rs`
- Modify: `crates/nakama-client/src/client/{request.rs,account.rs}`

**Interfaces:**
- Produces `pub(crate) async fn bearer_call<B, T>(inner: &Inner, route: &Route, query, body, session: &Session) -> Result<T, Error>`. Every bearer endpoint uses it from now on. Its behavior:
  1. If `!config.auto_refresh`, call with `session.token()`.
  2. If `session.expires_within(config.auto_refresh_threshold, now)`:
     - If `session.is_refresh_expired()`, return `Err(Error::SessionExpired)`.
     - Otherwise acquire `session.refresh_lock()`, **re-check** expiry (another caller may have refreshed already), refresh if still needed, then call.
  3. If the call returns `Error::Api { status: 401, .. }`, auto-refresh is on and no refresh happened during this call: refresh under the lock and retry **once**. A second 401 is returned as is.
  4. Every successful refresh replaces the handle's data and broadcasts the session on `session_refreshed` (shared with `session_refresh` from Task 6).

- [ ] **Step 1: Write the failing unit tests** in `refresh.rs` (`FakeHttpTransport`, fake JWTs relative to the real clock):
  - `no_refresh_when_fresh`: token exp = now + 3600. Exactly one request is recorded (`GET_ACCOUNT`).
  - `refresh_before_call_when_expiring`: exp = now + 5. Requests in order are `SESSION_REFRESH`, then `GET_ACCOUNT` with the new bearer token.
  - `sixty_second_tokens_do_not_refresh_every_call`: exp = now + 60. Two sequential `get_account` calls record zero refresh requests.
  - `refresh_expired_is_session_expired`: token exp = now + 5, refresh exp = now − 1. Result is `Err(Error::SessionExpired)` and no request is sent.
  - `clock_skew_401_refreshes_and_retries_once`: the first `GET_ACCOUNT` returns 401 and the second returns 200. Requests are `GET_ACCOUNT`, `SESSION_REFRESH`, `GET_ACCOUNT`, and the result is `Ok`.
  - `persistent_401_does_not_loop`: every `GET_ACCOUNT` returns 401. Exactly 3 requests (get, refresh, get), and the result is `Err(Error::Api { status: 401, .. })`.
  - `concurrent_calls_refresh_once`: exp = now + 5 and fake delay 100 ms. `futures::join!` five `get_account` calls on clones of the same `Session`. Exactly one `SESSION_REFRESH` is recorded, and all five `GET_ACCOUNT` requests carry the new token.
  - `auto_refresh_disabled`: exp = now + 5 with `auto_refresh: false`. One request with the old token, and no refresh.
  - `refresh_broadcasts`: a receiver from `session_refreshed()` gets the refreshed session.
- [ ] **Step 2: Run** `cargo test -p nakama-client refresh`. Expected: FAIL.
- [ ] **Step 3: Implement** `refresh.rs` and switch `get_account` and `session_logout` to `bearer_call`. `session_logout` must not trigger auto-refresh: it uses a plain call with the current token.
- [ ] **Step 4: Run** `cargo test -p nakama-client && cargo xtask itest`. Expected: PASS.
- [ ] **Step 5: Commit.** `feat: refresh sessions automatically with single-flight and 401 retry`

---

### Task 8: Bevy plugin

**Files:**
- Create: `crates/bevy_nakama/src/{resource.rs,task.rs,session_events.rs}`, `crates/bevy_nakama/tests/plugin.rs`
- Modify: `crates/bevy_nakama/src/lib.rs`, `crates/bevy_nakama/Cargo.toml` (dev-dep `nakama-client` with `test-util`)

**Interfaces:**
- Consumes: `Client`, `ClientConfig`, `Session`, `Error`, `Client::session_refreshed()` (Task 6), and the endpoint rule that futures are `Send + 'static`.
- Produces:

```rust
pub struct NakamaPlugin { /* config or prebuilt client */ }
impl NakamaPlugin {
    pub fn new(config: ClientConfig) -> Self;     // Client::new in build(); panics with a clear message on failure
    pub fn from_client(client: Client) -> Self;   // tests / custom transports
}
#[derive(Resource, Clone)] pub struct Nakama(pub Client);  // impl Deref<Target = Client>
#[derive(EntityEvent)] pub struct NakamaTaskDone<T: Send + Sync + 'static> {
    pub entity: Entity, pub result: Result<T, nakama_client::Error>,
}
pub trait NakamaCommandsExt {
    fn spawn_nakama_task<T, F>(&mut self, future: F) -> EntityCommands<'_>
    where T: Send + Sync + 'static, F: Future<Output = Result<T, nakama_client::Error>> + Send + 'static;
}
impl NakamaCommandsExt for Commands<'_, '_> { .. }
#[derive(Message, Clone)] pub struct SessionRefreshed { pub session: Session }
pub mod prelude { /* NakamaPlugin, Nakama, NakamaTaskDone, NakamaCommandsExt, SessionRefreshed, re-export nakama_client::{Session, AuthOptions, Error, ClientConfig} */ }
```

- `spawn_nakama_task` spawns an entity with a private `NakamaTask` component. The component holds `bevy::tasks::Task<Box<dyn FnOnce(&mut Commands, Entity) + Send>>`, created on `IoTaskPool::get()`. The future's output is mapped to a closure that triggers `NakamaTaskDone::<T>` on that entity. Callers attach handlers with `.observe(|done: On<NakamaTaskDone<T>>| ..)`.
- System `poll_nakama_tasks`, in `PreUpdate`: for each `NakamaTask`, `bevy::tasks::futures::check_ready(&mut task)`. It never blocks. When the task is ready it runs the closure, which triggers the event, then despawns the entity. Commands apply in order, so observers run first.
- System `forward_session_refreshed`, in `PreUpdate`: drains a private resource that wraps `broadcast::Receiver<Session>` with `try_recv` and writes `SessionRefreshed` messages. On `Lagged`, it logs a warning and continues.
- If `#[derive(EntityEvent)]` rejects the generic struct, implement `Event`/`EntityEvent` by hand. The public shape stays the same.

- [ ] **Step 1: Write the failing tests in `tests/plugin.rs`.** Use a headless `App` with `MinimalPlugins` and `NakamaPlugin::from_client(Client::with_transport(.., fake))`. A helper `fn update_until(app, cond, max_frames = 200)` sleeps 5 ms between updates.
  - `task_result_reaches_observer`: a Startup system calls `commands.spawn_nakama_task(nakama.authenticate_device("device-0001", AuthOptions::default()))` with `.observe(..)`, and the observer stores the result in a resource. Assert `Ok(session)` with `session.user_id() == "u1"`, and that the task entity no longer exists.
  - `task_error_reaches_observer`: fake returns 401. The observer receives `Err(Error::Api { status: 401, .. })`.
  - `two_tasks_are_not_confused`: two tasks with different device ids (fake returns JWTs whose `uid` echoes the id). Each observer receives its own result.
  - `slow_request_does_not_block_frame`: fake `with_delay(300 ms)`. Each `app.update()` while pending returns in under 50 ms.
  - `session_refreshed_message`: a task calls `session_refresh`. A system that reads `MessageReader<SessionRefreshed>` counts 1.
- [ ] **Step 2: Run** `cargo test -p bevy_nakama`. Expected: FAIL.
- [ ] **Step 3: Implement** `resource.rs`, `task.rs`, `session_events.rs` and `lib.rs` per Interfaces. Register `SessionRefreshed` with `app.add_message::<SessionRefreshed>()`.
- [ ] **Step 4: Run** `cargo test -p bevy_nakama`. Expected: PASS.
- [ ] **Step 5: Commit.** `feat: add Bevy plugin bridging client futures to entity events`

---

### Task 9: Desktop example and README quickstart

**Files:**
- Create: `crates/bevy_nakama/examples/login.rs`
- Modify: `README.md`, `.github/workflows/ci.yml` (the `integration` job also runs the example)

**Interfaces:**
- Consumes: the Task 8 prelude.

- [ ] **Step 1: Write `examples/login.rs`.**
  - Plugins: `MinimalPlugins` (with `ScheduleRunnerPlugin` looping), `LogPlugin` and `NakamaPlugin::new(ClientConfig::default())`.
  - A Startup system authenticates a device. The id is `NAKAMA_DEVICE_ID`, or `"bevy-nakama-example-device"` if the variable is unset.
  - Its observer logs `logged in as <user_id>` and spawns `get_account`.
  - That observer logs `username: <username>` and writes `AppExit::Success`.
  - Any `Err` is logged with `error!` and the app exits with `AppExit::error()`.
- [ ] **Step 2: Verify.** Start the server (`docker compose -f tests/server/docker-compose.yml up -d --build --wait`), then run `cargo run -p bevy_nakama --example login`. Expected: the log contains `logged in as` and `username:`, and the process exits 0. Stop the server afterwards.
- [ ] **Step 3: Update the README** with:
  - The unofficial disclaimer.
  - The supported platforms.
  - A quickstart showing `Cargo.toml` and the login snippet from the example.
  - A compatibility table with columns `bevy_nakama | nakama-client | Bevy | Nakama server` and the row `0.1 | 0.1 | 0.20 | 3.42`.
  - The TLS note: bundled roots by default, and the `platform-verifier` feature with its Android setup caveat.
  - A link to `PARITY.md`.
- [ ] **Step 4: Add the example run** to the CI `integration` job, after `cargo xtask itest` and inside the same server lifetime. Adjust `itest` to accept an `--keep-up` flag, or run the example within it.
- [ ] **Step 5: Commit.** `docs: add desktop login example and README quickstart`

---

### Task 10: Parity table, AGENTS.md and the porting skill

**Files:**
- Create: `xtask/src/parity.rs`, `PARITY.md`, `AGENTS.md`, `CLAUDE.md`, `.claude/skills/port-nakama-method/SKILL.md`
- Modify: `xtask/src/main.rs`, `.github/workflows/ci.yml`

**Interfaces:**
- `PARITY.md` columns: `| Name | Kind | nakama-cpp | Rust | Test | Status |`.
  - `Kind` is `REST` or `Realtime`.
  - `Status` is one of `todo`, `done`, `n/a`. `n/a` requires a reason in the `Rust` cell.
- Rows:
  - One per RPC in the swagger. Operation ids ending in `2` whose base name exists are extra bindings, not rows, which gives 90 REST rows.
  - One per field of the `oneof message` in `realtime.proto`'s `Envelope`, read via protox.
- `cargo xtask parity` fails when any of these holds:
  - A name is missing.
  - A name is duplicated.
  - A status is invalid.
  - A `done` row has an empty `Rust` or `Test` cell.
  - A row names something that no longer exists.
- `cargo xtask parity --write-missing` appends missing rows with status `todo`.

- [ ] **Step 1: Write the failing unit tests in `xtask/src/parity.rs`** against small in-memory tables:
  - `missing_row_fails`, `duplicate_row_fails`, `done_without_test_fails`, `unknown_row_fails`, `valid_table_passes`.
  - `extra_bindings_are_not_rows`: `RpcFunc2`, `ListStorageObjects2` and `WriteTournamentRecord2` collapse into their base names.
- [ ] **Step 2: Run** `cargo test -p xtask`. Expected: FAIL.
- [ ] **Step 3: Implement** `parity.rs`. Run `cargo xtask parity --write-missing` to create `PARITY.md`.
  - Fill the `nakama-cpp` column for every row from `NClientInterface.h` / `NRtClientInterface.h`, or write `—` when nakama-cpp lacks it (spec §2.1 list).
  - Mark the Task 6–7 endpoints `done` with their Rust method and test names.
- [ ] **Step 4: Run** `cargo xtask parity`. Expected: PASS. Add a CI job `parity`.
- [ ] **Step 5: Write `AGENTS.md`** with these sections:
  - **Purpose:** an unofficial Nakama client for Bevy; spec and plan paths.
  - **Layout:** the two crates, xtask, `proto/`, `tests/server/`.
  - **Commands:** `fmt`, `clippy -D warnings`, `cargo test --workspace`, `cargo xtask itest`, `cargo xtask codegen`, `cargo xtask parity`, `cargo deny check`, coverage.
  - **Rules:** the Global Constraints of this plan, written as rules.
  - **Definition of done:** every command above passes and `PARITY.md` is updated.
  - **Porting endpoints:** a pointer to `.claude/skills/port-nakama-method/SKILL.md`.
  - **Boundaries:** never edit `src/generated/`, never publish or push without the maintainer, never commit credentials or receipts.
- [ ] **Step 6: Write `CLAUDE.md`.** Its only content is `@AGENTS.md`.
- [ ] **Step 7: Write the skill.** `.claude/skills/port-nakama-method/SKILL.md` has frontmatter `name: port-nakama-method` and a `description` ("Use when implementing a Nakama REST endpoint or realtime message in nakama-client…"). The body is the spec §7.2 recipe made concrete:
  1. Find the route const in `src/generated/routes.rs` and the request/response messages in `proto/`. Parameters follow every proto field.
  2. Read the nakama-cpp interface doc comment, implementation and test. If nakama-cpp lacks the endpoint, use nakama-dotnet or nakama-js.
  3. Write the unit test (fake transport: route, method, query, body, auth header) and, when the server can exercise it, the `#[ignore]` integration test. Endpoints that need real credentials (social logins, purchase validation) instead get the spec §5.6 rule: assert that an invalid token or receipt gives `Error::Api` with a 4xx status.
  4. Implement following the endpoint rule in Task 6: `impl Future + Send + use<>`, owned args, `runtime.spawn`, `bearer_call` for bearer routes.
  5. Write the rustdoc, including the nakama-cpp name.
  6. Mark the `PARITY.md` row `done`.
  7. Run the definition-of-done commands.
- [ ] **Step 8: Commit.** `docs: add PARITY.md with check, AGENTS.md and port-nakama-method skill`

---

### Task 11: Social and generic authentication

**Files:**
- Modify: `crates/nakama-client/src/client/auth.rs`, `tests/auth.rs`, `PARITY.md`

**Interfaces:**
- Produces `#[derive(Debug, Clone, Default)] pub struct GameCenterCredentials { pub player_id: String, pub bundle_id: String, pub timestamp_seconds: i64, pub salt: String, pub signature: String, pub public_key_url: String }`. Tasks 12 and later plans reuse it.
- Methods. All return `Session`, use Basic auth, and send query `create` and `username` from `opts`. `sync` is sent as `sync=<bool>`:

| Method | Route | Body (`api::`) / extra query |
|---|---|---|
| `authenticate_apple(token: &str, opts)` | `AUTHENTICATE_APPLE` | `AccountApple{token, vars}` |
| `authenticate_google(token: &str, opts)` | `AUTHENTICATE_GOOGLE` | `AccountGoogle{token, vars}` |
| `authenticate_facebook(token: &str, import_friends: bool, opts)` | `AUTHENTICATE_FACEBOOK` | `AccountFacebook{token, vars}`; `sync` |
| `authenticate_facebook_instant_game(signed_player_info: &str, opts)` | `AUTHENTICATE_FACEBOOK_INSTANT_GAME` | `AccountFacebookInstantGame{..}` |
| `authenticate_game_center(creds: GameCenterCredentials, opts)` | `AUTHENTICATE_GAME_CENTER` | `AccountGameCenter{.., vars}` |
| `authenticate_steam(token: &str, import_friends: bool, opts)` | `AUTHENTICATE_STEAM` | `AccountSteam{token, vars}`; `sync` |
| `authenticate(provider: &str, payload: pbjson_types::Struct, opts)` | `AUTHENTICATE` | `AccountProvider{provider, payload, vars}` |

- [ ] **Step 1: Write the failing tests** following the port skill. Each method gets a unit test `<method>_builds_request`, asserting route path, `Basic` header, query (`sync=true` where applicable) and JSON body. Each also gets an `#[ignore]` integration test `<method>_rejects_invalid_token`, asserting `Err(Error::Api { status, .. })` with `(400..500).contains(&status)`. The generic `authenticate` integration test asserts an error for an unconfigured provider in the same way.
- [ ] **Step 2: Run** `cargo test -p nakama-client auth`. Expected: FAIL.
- [ ] **Step 3: Implement** the methods per the table.
- [ ] **Step 4: Run** `cargo test -p nakama-client && cargo xtask itest && cargo xtask parity`. Expected: PASS, with the 7 rows `done`.
- [ ] **Step 5: Commit.** `feat: add social and generic authentication`

---

### Task 12: Link and unlink

**Files:**
- Create: `crates/nakama-client/src/client/link.rs`, `crates/nakama-client/tests/link.rs`
- Modify: `crates/nakama-client/src/client/mod.rs`, `PARITY.md`

**Interfaces:**
- 20 methods. All take `session: &Session`, use `bearer_call` and return `()`.
  - `link_*` routes: `LINK_APPLE`, `LINK_CUSTOM`, `LINK_DEVICE`, `LINK_EMAIL`, `LINK_FACEBOOK`, `LINK_FACEBOOK_INSTANT_GAME`, `LINK_GAME_CENTER`, `LINK_GOOGLE`, `LINK`, `LINK_STEAM`.
  - `unlink_*` routes: the same names with the `UNLINK_` prefix.

| Method(s) | Args after `session` | Body (`api::`) |
|---|---|---|
| `link_device` / `unlink_device` | `id: &str` | `AccountDevice{id}` |
| `link_custom` / `unlink_custom` | `id: &str` | `AccountCustom{id}` |
| `link_email` / `unlink_email` | `email: &str, password: &str` | `AccountEmail{..}` |
| `link_apple` / `unlink_apple`, `link_google` / `unlink_google` | `token: &str` | `AccountApple` / `AccountGoogle` |
| `link_facebook` | `token: &str, import_friends: bool` | body `AccountFacebook`; query `sync` |
| `unlink_facebook` | `token: &str` | `AccountFacebook` |
| `link_facebook_instant_game` / `unlink_…` | `signed_player_info: &str` | `AccountFacebookInstantGame` |
| `link_game_center` / `unlink_game_center` | `creds: GameCenterCredentials` | `AccountGameCenter` |
| `link_steam` | `token: &str, import_friends: bool` | `LinkSteamRequest{account: AccountSteam{token}, sync: Some(import_friends)}` |
| `unlink_steam` | `token: &str` | `AccountSteam` |
| `link` / `unlink` | `provider: &str, payload: pbjson_types::Struct` | `AccountProvider` |

- [ ] **Step 1: Write the failing tests.** One unit test per method: `<method>_builds_request` (route, `Bearer` header, body; `sync` for `link_facebook`; nested `account` plus `sync` for `link_steam`). Integration tests:
  - `link_and_unlink_custom_roundtrip`: auth device, link custom, the account shows `custom_id`; unlink, and `custom_id` is empty.
  - `link_and_unlink_email_roundtrip`.
  - `link_second_device_then_unlink`.
  - `unlink_last_identity_is_rejected`: `Err(Error::Api { .. })`.
  - `link_<social>_rejects_invalid_token` for each social link: an `Api` 4xx error.
- [ ] **Step 2: Run** `cargo test -p nakama-client link`. Expected: FAIL.
- [ ] **Step 3: Implement** `link.rs` per the table.
- [ ] **Step 4: Run** `cargo test -p nakama-client && cargo xtask itest && cargo xtask parity`. Expected: PASS, with the 20 rows `done`.
- [ ] **Step 5: Commit.** `feat: add link and unlink for every provider`

---

### Task 13: Account update/delete and users

**Files:**
- Modify: `crates/nakama-client/src/client/account.rs`, `tests/account.rs`, `PARITY.md`

**Interfaces:**

| Method | Route | Request | Returns |
|---|---|---|---|
| `update_account(session: &Session, update: api::UpdateAccountRequest)` | `UPDATE_ACCOUNT` (PUT) | body = `update` | `()` |
| `delete_account(session: &Session)` | `DELETE_ACCOUNT` (DELETE) | — | `()` |
| `get_users(session: &Session, ids: &[&str], usernames: &[&str], facebook_ids: &[&str])` | `GET_USERS` | repeated query keys `ids`, `usernames`, `facebook_ids` | `api::Users` |

- [ ] **Step 1: Write the failing tests.**
  - Unit: `get_users_repeats_query_keys`: `ids=a&ids=b&usernames=c`, with no key sent for an empty slice.
  - Unit: `update_account_sends_put_body`: only the set fields appear in the JSON.
  - Integration: `update_account_changes_display_name`.
  - Integration: `get_users_by_id_and_username`: returns both users.
  - Integration: `delete_account_then_get_account_fails`: `Err(Error::Api { .. })`.
- [ ] **Step 2: Run** `cargo test -p nakama-client account`. Expected: FAIL.
- [ ] **Step 3: Implement** the three methods.
- [ ] **Step 4: Run** `cargo test -p nakama-client && cargo xtask itest && cargo xtask parity`. Expected: PASS.
- [ ] **Step 5: Commit.** `feat: add account update/delete and get users`

---

### Task 14: Community files, coverage gate and commit lint

**Files:**
- Create: `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `.github/ISSUE_TEMPLATE/{bug_report.yml,feature_request.yml,config.yml}`, `.github/pull_request_template.md`, `xtask/src/commits.rs`
- Modify: `xtask/src/main.rs`, `.github/workflows/ci.yml`, `README.md`

**Interfaces:**
- `cargo xtask commits <base-ref>`: every commit subject in `<base-ref>..HEAD` must match `^(feat|fix|refactor|docs|test|chore|perf|ci)(\([a-z0-9_-]+\))?!?: .+`. On failure it lists the offending subjects and exits 1.

- [ ] **Step 1: Write the failing unit tests in `commits.rs`.**
  - `accepts_valid`: `"feat: x"`, `"fix(client): y"`, `"refactor!: z"`.
  - `rejects_invalid`: `"Add stuff"`, `"feat:x"`, `"feature: x"`.
- [ ] **Step 2: Run** `cargo test -p xtask commits`. Expected: FAIL. **Step 3: Implement.** **Step 4: Run.** Expected: PASS.
- [ ] **Step 5: Ask the author** for (a) the GitHub repository URL and (b) the contact for Code of Conduct reports. Neither is in the spec. Add `repository` to `[workspace.package]` once known.
- [ ] **Step 6: Write the community files.**
  - `CODE_OF_CONDUCT.md`: Contributor Covenant 2.1, verbatim from contributor-covenant.org, with the author's contact.
  - `SECURITY.md`: report through GitHub private vulnerability reporting; supported versions are the latest release.
  - `CONTRIBUTING.md`: points to `AGENTS.md` for the rules and commands (one source of rules), and explains running the server, conventional commits and PARITY updates.
  - Issue forms: a bug form with fields for crate versions, Bevy version, Nakama server version, platform and repro; a feature form. `config.yml` sets `blank_issues_enabled: false`.
  - PR template: a checklist of the definition of done.
- [ ] **Step 7: Add CI jobs.**
  - `coverage` (with the server): `cargo llvm-cov --workspace --ignore-filename-regex '(src/generated/|xtask/)' --fail-under-lines 80 -- --include-ignored`, inside the itest server lifetime.
  - `commits` (pull_request only, `fetch-depth: 0`): `cargo xtask commits origin/${{ github.base_ref }}`.
- [ ] **Step 8: Verify.** Run `cargo xtask commits HEAD~3`, which must pass on this branch's commits. Then start the server and run `cargo llvm-cov --workspace --ignore-filename-regex '(src/generated/|xtask/)' --fail-under-lines 80 -- --include-ignored`. Expected: coverage is at least 80%. If it is below, add tests for the uncovered lines and do not lower the gate.
- [ ] **Step 9: Commit.** `chore: add community files, coverage gate and commit lint`

---

### Task 15: Agent harness with agentic-harness (interactive)

**Files:**
- Create or modify: whatever `harness-setup` proposes under `.claude/` (agents, orchestrator), plus its pointer in `CLAUDE.md`. Keep `@AGENTS.md` as the first line and keep `AGENTS.md` the single source of rules.

- [ ] **Step 1: Invoke the `agentic-harness:harness-setup` skill** in "extend" mode. Give it this context:
  - AGENTS.md is the rule source.
  - The existing skill is `.claude/skills/port-nakama-method`.
  - The spec process is superpowers specs/plans in `docs/superpowers/`.
  - The tracker is GitHub Issues.
  - Verification commands are as listed in AGENTS.md.
- [ ] **Step 2: Answer its questions with the author.** These cover tool discovery, the process layers, and approval of the file list. Do not answer them alone.
- [ ] **Step 3: Verify.** `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && cargo xtask parity` still pass, and `CLAUDE.md` still starts with `@AGENTS.md`.
- [ ] **Step 4: Commit.** `chore: add project agent harness`
