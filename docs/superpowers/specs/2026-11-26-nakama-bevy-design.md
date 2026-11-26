# nakama_bevy — Design

Date: 2026-11-26
Status: draft, awaiting approval

## 1. Intent

Build an open-source Rust client for [Nakama](https://heroiclabs.com/nakama/) that Bevy games can use on **mobile (Android, iOS) and desktop (Windows, Linux, macOS)**.

The main focus is **publishing it to the community** on crates.io. The author will also use it in their own games. Because it is a public crate, the target is **complete coverage of the Nakama 3.42 client API** (§2.1). `heroiclabs/nakama-cpp`, the most up-to-date official native SDK, is the floor and the primary reference. The crate also needs docs and examples good enough for strangers to adopt it.

The project ships with an **open-source harness**: rules, automated validations, and AI-agent guidance. Human and AI contributors then follow the same rules, and CI enforces every rule it can.

### Reference material

| Source | Role |
|---|---|
| `heroiclabs/nakama-cpp` (last commit 2026-07, includes `banGroupUsers`) | **Primary reference** for API surface and behavior: session handling, realtime protocol, heartbeat, events, error codes. Its integration test suite and test server module are the model for ours. |
| `heroiclabs/nakama-common` (`api/api.proto`, `rtapi/realtime.proto`) and `heroiclabs/nakama` (`apigrpc/apigrpc.proto`, `apigrpc.swagger.json`) | Source of truth for data types and REST routes. |
| `heroiclabs/nakama-rs` (last commit 2021) | Naming and test ideas only. Its dependencies (`qws`, `isahc`, `nanoserde`) are abandoned, so its code is not reused. |
| `lightsoutgames/bevy_nakama` (Bevy 0.5, about 60 lines) | Not used. |
| nakama-dotnet / nakama-js | **Secondary reference** for the endpoints nakama-cpp does not implement (§2.1), and for **auto session refresh** behavior, which nakama-cpp lacks (§5.4). |

Porting means reproducing **behavior and API coverage**, not translating C++ line by line. Most of nakama-cpp is C++ plumbing that has no Rust equivalent to port: CMake, vcpkg, curl/cpprest/wslay/libHttpClient adapters, JNI certificate loading.

## 2. Goals, non-goals, anti-goals

### Goals
- Every client endpoint of Nakama 3.42 has a Rust counterpart: all 90 RPCs in `apigrpc.proto` and every client-sent message in `realtime.proto`. Every server-sent realtime message is surfaced as an event. This is a superset of nakama-cpp's `NClientInterface` (about 75 methods), `NRtClientInterface` (about 40 methods) and `NRtClientListenerInterface` (about 20 events: connect, disconnect, error, channel message/presence, match data/presence, matchmaker matched, notifications, party events, status/stream presence/data).
- Works out of the box on Android, iOS, Windows, Linux and macOS, including HTTPS/WSS, with no Java/Gradle setup required by default.
- Idiomatic for Bevy users: realtime events arrive as Bevy messages, and request results flow back into the ECS.
- A Bevy-independent core that can be used and tested without Bevy (bots, tools, servers, other engines).
- Published on crates.io with docs, examples (desktop + Android + iOS) and a compatibility table.
- An open-source harness: CI-enforced rules plus AI-agent guidance (§7).

### Non-goals (for now; on the roadmap, at the very end)
- **Web / WASM** support.
- **Satori** client.

### Non-goals (not planned)
- gRPC transport (nakama-cpp has an optional gRPC client; we only use REST, like most Nakama SDKs).
- Automatic request retry with backoff (nakama-dotnet has it; roadmap item, after parity).
- Automatic socket reconnection (the lib reports disconnects and lets the game reconnect; see §5.6).
- Nakama server runtime / console API.

### Anti-goals (would make this a failure even if it technically works)
- A line-by-line C++ translation that reads like C++ in Rust.
- A core that depends on Bevy, so every Bevy release (roughly every 4 months) forces changes across the whole API.
- A callback-heavy API that fights the borrow checker and can't reach the Bevy `World`.
- HTTPS that silently fails on Android unless the game developer does extra platform setup.
- Per-method boilerplate in the Bevy plugin. Adding a Nakama method must not require touching the plugin.

### 2.1 API scope (decided with the author: nakama-cpp is the floor, not the ceiling)

nakama-cpp implements about 66 of the 90 REST endpoints in Nakama 3.42's `apigrpc.proto`. The crate covers **all 90**, plus realtime `PartyUpdate`, which nakama-cpp lacks. Endpoints nakama-cpp does not implement:

- **In-app purchases and subscriptions:** `ValidatePurchaseApple`, `ValidatePurchaseGoogle`, `ValidatePurchaseHuawei`, `ValidatePurchaseSamsung`, `ValidatePurchaseFacebookInstant`, `ValidatePurchase`, `ValidateSubscriptionApple`, `ValidateSubscriptionGoogle`, `ValidateSubscription`, `GetSubscription`, `ListSubscriptions`. These matter most for a mobile-focused crate.
- **Auth:** `AuthenticateFacebookInstantGame`, `LinkFacebookInstantGame`, `UnlinkFacebookInstantGame`, generic `Authenticate` / `Link` / `Unlink`.
- **Other:** `ImportSteamFriends`, `ListFriendsOfFriends`, `ListParties`, `DeleteTournamentRecord`, `Event`, `GetMatchmakerStats`, `Healthcheck`.

Rules that follow from this:
- **Method parameters follow the full 3.42 proto fields**, not nakama-cpp's narrower signatures. For example, `create_party` takes `label` and `hidden`, which nakama-cpp's `createParty(open, maxSize)` omits. Widening later would break the API of about 100 methods.
- For endpoints nakama-cpp lacks, the behavior reference is nakama-dotnet / nakama-js and the server's proto/swagger definitions.

## 3. Constraints

- **Language of public artifacts:** English. That covers code, docs, README, `AGENTS.md`, commits, PRs and issue templates.
- **Bevy:** support only the current Bevy release (0.20.x at time of writing). Each Bevy release gets a new `bevy_nakama` release and a row in the README compatibility table, which is the ecosystem convention.
- **Nakama server:** target 3.42.0 (latest at time of writing). Protos are pinned to the matching `nakama-common` / `nakama` versions.
- **Platforms:** Android, iOS, Windows, Linux, macOS.
- **License:** `MIT OR Apache-2.0`, with a `NOTICE` file crediting Heroic Labs. nakama-cpp and the `.proto` files are Apache-2.0, and ported behavior and generated code derive from them.
- **Trademark:** "Nakama" is Heroic Labs' trademark. The README must state clearly that this is an **unofficial** community project.
- **Engineering rules (from the author's global rules):** TDD (test first), at least 80% test coverage, conventional commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`, `chore:`, `perf:`, `ci:`), small focused files (200–400 lines typical, 800 max), functions under 50 lines, no hardcoded secrets.

## 4. Approaches considered

| | Approach | Trade-off | Decision |
|---|---|---|---|
| **A** | **Async core crate (no Bevy) + thin Bevy plugin crate** | Each method exists once, in the core. The plugin bridges results generically. Bevy upgrades only touch the small plugin. The core is testable against a real server without Bevy and reusable outside Bevy. Cost: two crates to version and publish. | **Chosen** |
| B | Everything as Bevy messages (`NakamaRequest` / `NakamaResponse` enums) | Very ECS-like and no async for users. But it needs two enums of about 115 variants each and manual request/response correlation. Each new Nakama method touches four places, and the whole API is tied to Bevy versions. | Rejected |
| C | Literal nakama-cpp port (client + `tick()` + callbacks/listener) | Easiest to port side by side with the C++. But callbacks need `'static + Send` closures that can't touch the Bevy `World`, forcing channel workarounds. This is the nakama-rs approach and the least Bevy-like. | Rejected |

TLS root certificates were a separate decision (§5.3). The options were bundled Mozilla roots (`webpki-roots`) or the OS verifier (`rustls-platform-verifier`). Chosen: **bundled roots by default, OS verifier as an opt-in Cargo feature.**

## 5. Design (decided parts)

### 5.1 Workspace layout

A Cargo workspace with two published crates (both names are free on crates.io as of 2026-11-26):

- **`nakama-client`**: the core. Pure Rust, async, no Bevy dependency. Contains the REST client, realtime client, session, error types, generated protocol types and transports.
- **`bevy_nakama`**: the Bevy plugin. Depends on `nakama-client` and `bevy`. Bridges async results and realtime events into the ECS.

Plus non-published members as needed: examples, integration tests, the test server module and codegen tooling.

### 5.2 Core (`nakama-client`)

- **Protocol types are generated from the `.proto` files** (`api.proto`, `realtime.proto`), the same way nakama-cpp does it. They are not hand-written.
- **REST client** via `reqwest` 0.13. **Realtime client** via `tokio-tungstenite`. Both sit behind **transport traits** (mirroring nakama-cpp's `NHttpTransportInterface` / `NRtTransportInterface`), which keeps a future WASM transport possible without changing the client API.
- **Async runtime:** tokio. `reqwest` and `tokio-tungstenite` require it, and Bevy's own task pools are not tokio. The core must work whether or not the caller already runs a tokio runtime.
- **Realtime protocol:** Protobuf by default (nakama-cpp's default, recommended for production). JSON is selectable for debugging traffic.
- **Heartbeat:** same behavior as nakama-cpp. Configurable interval. If the server stops answering, the client reports a disconnect with a heartbeat-failure reason.
- **Errors:** typed errors carrying the HTTP status and the gRPC/Nakama error code (nakama-cpp's `NError` / `NRtError` are the model). No panics on server or network errors.
- **Logging:** `tracing`, which is what Bevy uses.
- **Session:** exposes token, refresh token, user id, username, expiry, `is_expired` / `is_refresh_expired`, vars. Can be restored from `(token, refresh_token)`, like nakama-cpp's `restoreSession`, so games can persist login across app launches. The lib never decides where tokens are stored; the game does.

### 5.3 TLS (decided with the author)

Why nakama-cpp has special certificate code: on Android, the system CA store is only reachable from Java (`KeyStore "AndroidCAStore"`). nakama-cpp ships `AndroidCA.java`, which reads it, and passes the PEM bytes to C++ via `JNI_OnLoad`, where curl gets them through `CURLOPT_CAINFO_BLOB`. Its own TODO says this doesn't support NativeActivity apps, and NativeActivity is one of the ways Bevy runs on Android. So we don't copy it.

Decision:
- **Default: bundled Mozilla roots (`webpki-roots`) with rustls using the `ring` crypto provider.** It works identically on every platform with zero setup.
- **Opt-in Cargo feature: `rustls-platform-verifier`** for developers who want the OS verifier (respects OS CA updates and extra installed CAs; on Android it requires the developer to add its Gradle package and initialize it with the JNI context).
- **Important:** `reqwest` 0.13's default TLS is rustls + `rustls-platform-verifier` + `aws-lc-rs`. That combination breaks on Android without setup, and `aws-lc-rs` is painful to cross-compile for Android and iOS. So the core must **not** use reqwest's default TLS features. It must build its own rustls `ClientConfig` (ring + webpki-roots) and hand it to reqwest (e.g. `rustls-no-provider` + `use_preconfigured_tls`). The websocket transport must use the same TLS configuration.

### 5.4 Automatic session refresh (decided with the author; deviates from nakama-cpp)

nakama-cpp never refreshes a session on its own: the game must call `authenticateRefresh`. nakama-dotnet and nakama-js do it automatically. Nakama's default `session.token_expiry_sec` is **60 seconds** (refresh token: 3600 s), so without auto-refresh every game would reimplement the same logic.

Decision:
- **Auto-refresh is on by default and can be disabled.** Before an authenticated call, if the session token is expired or about to expire, the client refreshes it using the refresh token, then makes the call.
- The "about to expire" threshold is configurable. Its default must not trigger a refresh on every call when tokens live 60 s.
- When a refresh happens, the game must be told, with the new session, so it can persist the new tokens. In Bevy this is a message.
- If the refresh token itself is expired, the call fails with a distinct, typed error, so the game can send the player back to login.

### 5.5 Bevy plugin (`bevy_nakama`)

Shape (illustrative; exact names are the builder's call within the constraints below):

```rust
fn login(nakama: Res<Nakama>, mut tasks: NakamaTasks) {
    tasks.run(nakama.authenticate_device("device-id"));
}
fn on_login(mut results: MessageReader<NakamaResult<Session>>) { /* ... */ }
fn in_match(mut data: MessageReader<MatchData>) { /* realtime event */ }
```

Constraints:
- The plugin exposes the core client as a resource and bridges **any** core future generically. There is no per-method code in the plugin (anti-goal §2).
- Results come back into the ECS on the main thread without blocking a frame: polled each frame from a non-blocking channel or equivalent.
- **Results must be correlatable to their request.** If two systems each start an authenticate call, each must be able to tell which result is theirs. A request handle/id in the result, or results delivered to an entity-targeted observer, are both acceptable.
- **Every realtime listener event is a Bevy message** (`#[derive(Message)]`, read with `MessageReader`). Connect, disconnect (with reason), error and session-refreshed are messages too.
- **Mobile background:** when the OS suspends the app, the socket usually drops. The plugin reports the disconnect (with reason) and offers an easy way to reconnect when the app resumes, using Bevy's app lifecycle messages. Reconnecting is the game's decision, not automatic.
- Configuration (server host/port/SSL, server key, protocol, heartbeat, auto-refresh, timeouts) is passed when adding the plugin.

### 5.6 Testing

- **TDD:** tests are written before the implementation.
- **Unit tests** in the core with a fake transport (no network).
- **Integration tests** against a real Nakama 3.42 + Postgres in Docker Compose. This mirrors nakama-cpp's `integrationtests/server` (`docker-compose.yml` plus a Go runtime module registering a `test_match` authoritative match and test RPCs such as `clientrpc.rpc`, `clientrpc.send_notification`, `clientrpc.create_authoritative_match`, `clientrpc.create_tournament`). Adapting that module (Apache-2.0) is allowed, with attribution.
- nakama-cpp's test list (`integrationtests/src/test_*.cpp`, `realtime/test_*.cpp`) is the checklist of behaviors to cover.
- **Endpoints that can't be tested end to end** need real store receipts or third-party provider credentials: purchase/subscription validation and social logins (Apple, Google, Facebook, Facebook Instant, Game Center, Steam). For these, tests verify that the request is built correctly (route, method, body) with a fake transport. Against the live server, they verify that an invalid receipt or token is rejected with the expected typed error. No real credentials or receipts are ever committed.
- **Bevy plugin tests** run headless (`MinimalPlugins`).
- **Coverage gate: 80%.**

### 5.7 Parity tracking

A `PARITY.md` table has one row per endpoint in `apigrpc.proto` and per client-sent and server-sent message in `realtime.proto`. Each row records the nakama-cpp counterpart (or "not in nakama-cpp"), the Rust counterpart, its test and its status. The rows are derived from the protos, so the table can't silently miss endpoints. It is the single source for "how complete is this crate" for users and contributors, and the porting skill (§7.2) updates it.

### 5.8 Delivery order

1. **Foundation:** workspace, harness (§7), CI, Nakama in Docker, proto codegen, TLS setup.
2. **Login and session:** all authenticate/link/unlink methods (including generic and Facebook Instant), refresh (including auto-refresh), logout, account, users, healthcheck. **This phase ships the Bevy plugin and a desktop example,** to validate approach A early.
3. **Realtime:** connect/heartbeat/disconnect, matches (create/join/leave/data), matchmaker, chat, parties (including `PartyUpdate`), status, streams, realtime RPC, all events.
4. **Social and data:** friends (including Steam import and friends-of-friends), groups, storage, leaderboards, tournaments (including record deletion), notifications, channel messages, parties listing, matchmaker stats, events, REST RPC.
4b. **Purchases and subscriptions:** all validate-purchase / validate-subscription endpoints, `GetSubscription`, `ListSubscriptions`.
5. **Mobile examples (Android, iOS) and documentation:** guide-style docs, README, compatibility table. The first crates.io release happens when the author decides the scope is ready; the builder must not publish without approval.
6. **Roadmap, last:** automatic retry, Web/WASM transport, Satori.

## 6. Repository and release conventions

- Hosted on GitHub. CI on GitHub Actions. Issues and PRs on GitHub.
- Conventional commits. Releases and changelogs automated with `release-plz`.
- README states the crate is unofficial and includes the Bevy ↔ crate compatibility table.

## 7. Harness (decided with the author: both parts)

The principle: **rules are written once and apply to every contributor, human or AI.** Humans read `CONTRIBUTING.md`, agents read `AGENTS.md`, and CI enforces every rule that can be checked automatically. A rule CI cannot check is a guideline.

### 7.1 CI gates (block merge)
- `cargo fmt --check`
- `cargo clippy` with warnings as errors
- Unit tests
- Integration tests against Nakama 3.42 in Docker
- Build for Android (`aarch64-linux-android`; the GitHub Ubuntu runners include the NDK) and iOS (`aarch64-apple-ios`, on a macOS runner). This checks the build only and does not run on devices.
- `cargo-deny` (licenses, advisories, banned/duplicate deps)
- `cargo-semver-checks` (from the first published version on)
- Coverage ≥ 80%
- Conventional-commit format check
- Docs build (`cargo doc`) without warnings

### 7.2 AI-agent part
- **`AGENTS.md`** at the repo root, the cross-tool convention (Claude, Codex, Cursor, …). It holds the project rules, the exact verification commands, and scope boundaries. **`CLAUDE.md` only imports `AGENTS.md`.**
- **Project skill "port a Nakama method"**: the repeatable recipe for the roughly 140 endpoints and messages: (1) find its proto messages and REST route (the source of truth for parameters); (2) find it in nakama-cpp (interface, implementation, tests), or in nakama-dotnet/js if nakama-cpp lacks it; (3) write the failing test, following §5.6's rule for endpoints that can't be tested end to end; (4) implement in the core; (5) document it; (6) update `PARITY.md`. One recipe keeps every port consistent no matter who does it.
- Agents and skills under `.claude/` are built with the author's `agentic-harness` plugin (`harness-setup`) during phase 1. Its tool-discovery and process-layer questions (spec process, tracker) are answered then. The existing choices are superpowers specs/plans in `docs/superpowers/` and GitHub Issues.

### 7.3 Community files
- `README.md` (unofficial disclaimer, quickstart, compatibility table), `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md` (Contributor Covenant), `SECURITY.md`, issue and PR templates, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `CHANGELOG.md` (generated).

## 8. Left to the builder

- Exact public API names and signatures in both crates, within the constraints above.
- Codegen tool choice (e.g. `prost` + a protobuf-JSON serde layer) and how REST routes are derived. With all 90 endpoints in scope, deriving them from the `apigrpc.proto` HTTP annotations (or the swagger) is preferred over hand-writing each route. The REST JSON encoding (field naming, enum and int64 encoding) must be verified against a live Nakama server.
- Whether public API types are the generated proto types directly or thin idiomatic wrappers.
- The mechanism for sharing the tokio runtime between the core and Bevy.
- MSRV (at least what Bevy 0.20 requires).
- Whether the two crates are versioned in lockstep or independently.
- Default values for timeouts, the heartbeat interval and the auto-refresh threshold (within §5.4's constraint).
