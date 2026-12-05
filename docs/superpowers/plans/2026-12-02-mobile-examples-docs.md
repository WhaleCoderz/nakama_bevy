# Phase 5: Mobile Examples, Socket Robustness and Guides Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the crate's mobile promise checkable. This phase adds:
- a runnable Android and iOS example app;
- three socket fixes for sleeping, stalling and clock-skewed phones;
- guide-style docs.

**Architecture:**
- **`nakama-client`.** Three platform-neutral socket fixes, in the connection driver (`socket/driver.rs`, `socket/heartbeat.rs`) and the connect attempt (`socket/mod.rs`). Each is test-first on `FakeSocketTransport`.
- **The example, `examples/mobile/`.** A Bevy app crate outside the workspace, with its own lockfile. It is wrapped in Gradle and Xcode projects copied from Bevy 0.20.1's `examples/mobile`.
- **CI.** It builds the APK and the iOS simulator app.
- **Docs.** The guides are rustdoc chapters in `bevy_nakama`. The README gains mobile and socket sections.

**Tech Stack:**
- Rust 2024, tokio, Bevy 0.20.1.
- `cargo-ndk` 4, Gradle 8.6 with AGP 8.4.0 and GameActivity 4.4.0.
- Xcode, on the macOS CI runner only.
- The Docker Nakama 3.42 test server (`tests/server/`), and the Android emulator AVD `nakama_api36` (API 36, x86_64).

**Spec:** `docs/superpowers/specs/2026-12-02-mobile-examples-docs-design.md`. Its parent is `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md`.

**Orchestrator checkpoints (not tasks):**
- QA 1 runs after Task 3 (the realtime socket area).
- QA 2 runs after Task 9.
- Then comes the final branch review.
- After Task 7, the controller pushes `feat/mobile-5` and routes CI failures back through the fix loop (spec §7).

## Global Constraints

- **Crate boundaries.** `nakama-client` must not depend on Bevy. `bevy_nakama` gains no per-endpoint and no per-platform code. This phase changes no `bevy_nakama` source except the doc-only guide module.
- **Versions.**
  - `edition = "2024"`, `rust-version = "1.97.1"`, Nakama server `3.42.0`.
  - `bevy_nakama` keeps Bevy `0.20` with `default-features = false`.
  - The example uses Bevy `0.20` with `default-features = false`, plus only the features it needs to show UI text in a window on Android, iOS and Linux. That means no audio and no gamepad.
- **TLS.** rustls `0.23` with `ring` and `webpki-roots`. `aws-lc-rs` and `aws-lc-sys` are banned. `cargo deny check` stays green for the workspace and for the example.
- **The example crate:**
  - path `examples/mobile/`, package `nakama_mobile_example`, `publish = false`, `license = "MIT OR Apache-2.0"`;
  - `[lib] crate-type = ["lib", "cdylib"]`, with `src/main.rs` re-exporting `main`, as in Bevy's template;
  - listed in the root `Cargo.toml` under `[workspace] exclude = ["examples/mobile"]`, with its own committed `Cargo.lock`;
  - it depends on `bevy_nakama = { path = "../../crates/bevy_nakama" }`.
- **Android.** Copied from Bevy 0.20.1 `examples/mobile/android_example`, into `examples/mobile/android/`:
  - AGP `8.4.0`, Gradle `8.6`, `compileSdk 34`, `minSdk 31`, `targetSdk 33`, `games-activity` `4.4.0`;
  - `abiFilters 'arm64-v8a', 'x86_64'`;
  - application id and namespace `io.github.whalecoderz.nakamaexample`, with `android.app.lib_name` `nakama_mobile_example`;
  - the `INTERNET` permission;
  - a network security config that permits cleartext only for `10.0.2.2`, `127.0.0.1` and `localhost`.
- **iOS.** Bevy's `bevy_mobile_example.xcodeproj`, `build_rust_deps.sh` and `ios-src/Info.plist`, renamed and placed under `examples/mobile/ios/`:
  - `IPHONEOS_DEPLOYMENT_TARGET = 12.0`;
  - the same bundle id as the Android application id;
  - `NSAppTransportSecurity` → `NSAllowsLocalNetworking` = `true`.
- **Server address.** It is read at build time with `option_env!`:
  - `NAKAMA_HOST`: default `10.0.2.2` on `target_os = "android"`, `127.0.0.1` elsewhere;
  - `NAKAMA_PORT`: default `7350`;
  - `NAKAMA_SSL`: default `false`;
  - `NAKAMA_SERVER_KEY`: default `defaultkey`.
- **Status lines,** exact text. Each one is shown on screen and logged with `info!`:
  - `logging in`
  - `logged in as <user id>`
  - `socket connected`
  - `joined room <name>`
  - `messages: <n>`
  - `disconnected: <reason>`
  - `reconnecting`
  - `reconnected`
- **No secrets.** The only key is `defaultkey`. The device id is random for each launch. Tokens never appear in `Debug` output, logs or status lines.
- **No `unsafe`.** The example sets its own `[lints.rust] unsafe_code = "forbid"`. Only if `#[bevy_main]` fails to compile under it may the example lower that one lint, with a comment that names the generated Android entry point.
- **Attribution.** Every file copied from Bevy is credited (Bevy, MIT OR Apache-2.0, `examples/mobile` at v0.20.1) in `examples/mobile/README.md` and in `NOTICE`.
- **Pushing.** Implementers never push. Only the controller pushes, only `feat/mobile-5`, and never `main`.
- **Code shape.**
  - Rust files are 200-400 lines (800 at most), functions under 50 lines.
  - The test comes first.
  - Line coverage stays at or above 80%, excluding `src/generated/` and `xtask/`. The example is outside the workspace, so coverage never sees it.
  - Never edit `crates/nakama-client/src/generated/`.
- **Checks.**
  - Tasks 1-3 and 8 run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` and `cargo xtask itest`.
  - Tasks 4-7 also run the example's own checks:
    - `cargo fmt --manifest-path examples/mobile/Cargo.toml --check`;
    - `cargo clippy --manifest-path examples/mobile/Cargo.toml --all-targets -- -D warnings`;
    - `cargo test --manifest-path examples/mobile/Cargo.toml`;
    - `cargo deny --manifest-path examples/mobile/Cargo.toml check`.
  - Task 9 runs every command in `AGENTS.md` → Commands. Coverage needs `LLVM_COV=/usr/bin/llvm-cov LLVM_PROFDATA=/usr/bin/llvm-profdata`.
- **Docker.** Touch only the `tests/server` compose project. Never remove Docker volumes or images.

## Review Focus

1. **`disconnect()` while a write is stalled.** It must still resolve, within `request_timeout` plus the 1 s close bound. It must not hang on the stalled sink (Task 1).
2. **Traffic in one direction only.** A socket that only receives, or only sends unacked frames (a spectator, or a match-data streamer), still has its silent death reported as a heartbeat failure (Task 2).
3. **Two 401s for one stale token.** A socket connect and a bearer call that both hit a 401 for the same stale token cause exactly one refresh request (Task 3).
4. **The server stays down while the app retries.** Exactly one reconnect attempt is in flight at a time. A failed attempt schedules the next one, and no attempt fails with `AlreadyConnected` (Task 4).
5. **A stray or repeated `SocketDisconnected`.** One that arrives before the first connect has finished, or a second one while already reconnecting, starts no second retry loop (Task 4).

---

## File structure

| File | Responsibility |
|---|---|
| `crates/nakama-client/src/socket/driver.rs`, `driver_tests.rs` | bounded writes and close frame; feeding received frames to the heartbeat |
| `crates/nakama-client/src/socket/heartbeat.rs` | the receive clock and the new wake rule |
| `crates/nakama-client/src/socket/mod.rs`, `socket/tests.rs` | 401 refresh-and-retry in `Attempt::run` |
| `crates/nakama-client/src/client/refresh.rs` | `with_bearer` visibility, shared with the socket |
| `crates/nakama-client/src/socket/config.rs` | rustdoc of `request_timeout` and `heartbeat_interval` |
| `crates/nakama-client/src/testing.rs` | `FakeSocketTransport::stall_writes`; a queue in `fail_next_connect` |
| `crates/nakama-client/tests/realtime_lifecycle.rs` | the live 401 retry test |
| `examples/mobile/{Cargo.toml,Cargo.lock,src/*.rs,README.md}` | the example app |
| `examples/mobile/android/**` | the Gradle project |
| `examples/mobile/ios/**` | the Xcode project, build script and `Info.plist` |
| `Cargo.toml` (root) | `exclude = ["examples/mobile"]` |
| `.github/workflows/ci.yml` | the mobile jobs |
| `crates/bevy_nakama/src/guide.rs`, `crates/bevy_nakama/guide/*.md` | the guide chapters |
| `crates/nakama-client/src/lib.rs` | the non-Bevy quickstart in the crate docs |
| `README.md`, `NOTICE`, `docs/follow-ups.md` | docs and tracking |

---

### Task 1: Bounded socket writes

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/socket/driver.rs`, `socket/driver_tests.rs`, `socket/config.rs` (rustdoc), `src/testing.rs`

**Interfaces:**
- Produces:
  - `FakeSocketTransport::stall_writes(&self)`: from then on, the fake's sink returns `Poll::Pending` from `poll_ready` and never wakes.
  - `pub(super) const WRITE_TIMEOUT_REASON: &str = "socket write timed out"` in `driver.rs`.
- Behaviour:
  - Every frame write in `Driver::write` is bounded by `ctx.request_timeout`. When it runs out, the connection ends with `DisconnectInfo { code: close_code::TRANSPORT_ERROR /* 4001 */, reason: WRITE_TIMEOUT_REASON.into(), remote: false }`, and no close frame is attempted on the stalled sink.
  - `Driver::close` bounds its close-frame write by the existing `CLOSE_ACK_TIMEOUT` (1 s).
  - The unbounded command queue is unchanged.

- [ ] **Step 1: Write the failing tests** in `driver_tests.rs`, with `#[tokio::test(start_paused = true)]` and `request_timeout` = 2 s in the harness context:

```rust
async fn stalled_write_ends_the_connection_with_a_transport_error()
// harness with heartbeat None; h.fake.stall_writes(); h.send_match_data() (do not await its result yet)
// at 1_999 ms: h.disconnects() is empty
// at 2_001 ms: h.disconnects() == vec![DisconnectInfo { code: 4001, reason: "socket write timed out".into(), remote: false }]
// the send's `written` result is Err(Error::Disconnected(info)) with that same info

async fn disconnect_with_a_stalled_writer_still_finishes()
// h.fake.stall_writes(); send a Disconnect command; its `done` resolves by 3_100 ms
// (the queued write times out at 2 s, or the close frame gives up after 1 s)

async fn stalled_write_fails_pending_requests_with_disconnected()
// a match_create request is pending when the writes stall; a later send stalls;
// the pending request resolves Err(Error::Disconnected(info)) with code 4001
```

- [ ] **Step 2: Run them and confirm they fail.** Run: `cargo test -p nakama-client socket::driver::tests::stalled -- --nocapture`. Expected: FAIL. `stall_writes` does not exist, or the test hangs until the 5 s guard.
- [ ] **Step 3: Implement `stall_writes`, the bounded `write` and the bounded `close`** as in Interfaces. In the rustdoc of `SocketConfig::request_timeout`, add that the timeout also bounds each frame write, and that a write that runs out closes the socket with 4001.
- [ ] **Step 4: Run the checks.** Run the task-level checks from Global Constraints. Expected: all pass, and the existing heartbeat and close tests are unchanged.
- [ ] **Step 5: Commit.**

```bash
git add crates/nakama-client/src
git commit -m "fix: bound realtime socket writes by request_timeout"
```

### Task 2: Receive-idle watchdog

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/socket/heartbeat.rs`, `socket/driver.rs`, `socket/driver_tests.rs`, `socket/config.rs` (rustdoc)

**Interfaces:**
- Consumes: the harness helpers `at`, `send_match_data`, `pings`, `assert_heartbeat_failure`, `answer_pings` in `driver_tests.rs`.
- Produces: `Heartbeat::received(&mut self)`, which restarts a new `last_received` clock. `Driver::on_frame` calls it for every frame it receives, including pushes, replies and frames that do not decode.
- Wake rule, replacing step 3 of `Heartbeat::next_wake`:
  - The ping is due at `min(last_sent, last_received) + interval`.
  - Steps 1 and 2 are unchanged: a pong deadline takes priority, and pending requests hold the ping.
  - `heartbeat_interval: None` still sends no pings.
  - Spec ruling: unacked sends no longer postpone the ping, and pending requests still do, because their own timeout stands in for it (nakama-cpp's rule).
- Rustdoc: update the module doc of `heartbeat.rs` and `SocketConfig::heartbeat_interval`. Say that this departs from nakama-cpp, which pings only when nothing was *sent*, and why: a streaming game never goes idle.

- [ ] **Step 1: Write the failing tests.**
  - Unit tests in `heartbeat.rs`:
    - `receiving_alone_does_not_postpone_the_ping`: `sent()` at 0 and `received()` at 4 s, interval 5 s. `next_wake(false)` is 5 s after start.
    - `sending_alone_does_not_postpone_the_ping`: the mirror case.
  - Driver tests (paused clock, heartbeat 5 s):

```rust
async fn streaming_sends_without_replies_still_ping()
// h.send_match_data() every 1_000 ms from 0 to 12_000; nothing is received
// at 5_100: h.pings() == 1;  at 10_100: h.assert_heartbeat_failure()

async fn receiving_without_sending_still_pings()
// the fake pushes a match-data envelope every 1_000 ms; nothing is sent
// at 5_100: h.pings() == 1 (pre-existing behaviour, pinned here)

async fn two_way_traffic_without_pings_stays_quiet()
// send and receive every 1_000 ms up to 20_000; h.pings() == 0 and no disconnect
```

- [ ] **Step 2: Run them and confirm they fail.** Run: `cargo test -p nakama-client heartbeat`. Expected: `streaming_sends_without_replies_still_ping` fails with zero pings, and `received` does not exist yet.
- [ ] **Step 3: Implement `received`, the new wake rule and the `on_frame` call,** then update the rustdoc.
- [ ] **Step 4: Run the checks.** Run the task-level checks. Expected: all pass. The existing `recent_send_postpones_the_ping` test now needs a received frame as well, or it changes meaning. Adjust only that test's setup and say so in the report. Never weaken its assertion.
- [ ] **Step 5: Commit** with `feat: ping when the realtime socket has received nothing for an interval`.

### Task 3: Refresh and retry once after a 401 on socket connect

**Implementer:** `nakama-porter`

**Files:**
- Modify: `crates/nakama-client/src/socket/mod.rs`, `socket/tests.rs`, `client/refresh.rs`, `src/testing.rs`, `tests/realtime_lifecycle.rs`

**Interfaces:**
- Consumes:
  - `with_bearer(inner, session, retry_on_401: fn(&str) -> bool, send)` from `client/refresh.rs`. Raise it from `pub(super)` to `pub(crate)`.
  - `upgrade_rejection(401)` from `transport/websockets.rs`, which gives `Error::Api { status: 401, code: Unauthenticated, message: "" }`.
- Produces:
  - `Attempt::run` connects through `with_bearer(&client, &session, |_| true, |data| connect with data.token)`. The URL is rebuilt from the snapshot's token on each try.
  - The pre-connect `ensure_session_fresh` call goes away, because `with_bearer` already refreshes an expiring session first. The rule is that of bearer calls: no retry right after a pre-connect refresh, and none without a refresh token.
  - The refresh goes through `refresh()`, so `session_refreshed` broadcasts it and Bevy's `SessionRefreshed` sees it.
  - `FakeSocketTransport::fail_next_connect` queues errors, so calling it twice fails the next two connects.
- Rustdoc of `Socket::connect` and `reconnect`: one refresh and retry after a 401 when `auto_refresh` is on (clock skew), the cases where there is none, and that the new session is broadcast.

- [ ] **Step 1: Write the failing unit tests** in `socket/tests.rs`:

```rust
async fn connect_refreshes_and_retries_once_after_401()
// fake.fail_next_connect(upgrade_rejection(401)); connect(&session(), true) is Ok
// fake.connects().len() == 2; the second URL's token != the first's
// exactly one request to REFRESH_PATH; client.session_refreshed() receiver gets one session

async fn connect_401_twice_returns_the_error()
// two queued 401s → Err(Error::Api { status: 401, .. }); connects == 2; refreshes == 1; !socket.is_connected()

async fn connect_401_with_auto_refresh_off_is_not_retried()
// connects == 1; refreshes == 0

async fn connect_401_without_a_refresh_token_is_not_retried()
// Session::restore(token, "") → connects == 1; refreshes == 0

async fn connect_and_bearer_call_401_on_the_same_token_refresh_once()
// Review Focus 3: a socket connect and a bearer call share one stale token and run together
// under tokio::join!; the fake HTTP transport answers the first non-refresh request with 401,
// and the fake socket fails the first connect with 401 → one request to REFRESH_PATH in total,
// and both calls succeed
```

- [ ] **Step 2: Write the failing live test** `connect_with_a_rejected_token_refreshes_and_connects` in `tests/realtime_lifecycle.rs`:
  - `session = device_session(&client)`;
  - `stale = Session::restore(&fake_jwt(user_id, username, 4_000_000_000, &[]), &session.refresh_token())`;
  - `socket.connect(&stale, false)` is `Ok`;
  - `stale.token()` differs from the fake JWT;
  - `socket.ping()` is `Ok`.

  The existing `connect_with_bad_token_is_401` has no refresh token, and it must keep passing unchanged.
- [ ] **Step 3: Run them and confirm they fail.**
  - Run: `cargo test -p nakama-client socket::tests::connect_` and `cargo xtask itest`.
  - Expected: the new tests fail. The first unit test gets `Err(Api { status: 401 })`.
- [ ] **Step 4: Implement** as in Interfaces.
- [ ] **Step 5: Run the checks.** Run the task-level checks, `cargo xtask itest` included. Expected: all pass.
- [ ] **Step 6: Commit** with `fix: refresh and retry once after a 401 on socket connect`.

### Task 4: The example app crate

**Implementer:** `bevy-integrator`

**Files:**
- Create:
  - `examples/mobile/Cargo.toml`, `Cargo.lock`;
  - `examples/mobile/src/{lib.rs,main.rs,config.rs,status.rs,flow.rs,reconnect.rs}`;
  - `examples/mobile/README.md` (the desktop and server-address sections).
- Modify: `Cargo.toml` (root `exclude`)

**Interfaces:**
- Consumes: `NakamaPlugin`, `Nakama`, `NakamaSocket`, `NakamaCommandsExt::spawn_nakama_task`, `NakamaTaskDone<T>`, `SocketConnected`, `SocketDisconnected`, `ChannelMessageReceived` from `bevy_nakama::prelude`, and `Socket::{connect, reconnect, join_chat, write_chat_message}`.
- Produces, for Tasks 5 and 6:
  - `lib.rs`: `#[bevy_main] pub fn main()`, the entry point that the Android `lib_name` and the iOS `--bin nakama_mobile_example` load;
  - `config::client_config() -> ClientConfig`, which reads the four `option_env!` values from Global Constraints;
  - `status::Status`, an enum whose `Display` gives exactly the status lines in Global Constraints;
  - `status::StatusLog`, a resource with `push(&mut self, status: Status)` that logs with `info!` and updates the on-screen text;
  - `reconnect::Reconnect`, a plain state machine with no Bevy types in its logic:
    - `on_disconnected(&mut self)`;
    - `tick(&mut self, elapsed: Duration) -> bool` (true means start an attempt now);
    - `on_attempt_failed(&mut self)`;
    - `on_connected(&mut self)`;
    - the retry interval is a named constant.
- Behaviour (spec §5.2):
  - Device auth with a random device id.
  - Connect with `create_status = true`.
  - Join a `Room` chat channel.
  - Write a chat message every few seconds, and count the `ChannelMessageReceived` messages from this user.
  - On `SocketDisconnected`, run `Reconnect`. An attempt calls `socket.reconnect()`, which refreshes an expiring session first. On success, rejoin the room and show `reconnected`.

- [ ] **Step 1: Write the failing unit tests** in `reconnect.rs` and `status.rs`:

```rust
fn a_disconnect_schedules_one_attempt_after_the_interval()
// on_disconnected(); tick(interval - 1ms) == false; tick(1ms) == true; tick(interval*3) == false (in flight)

fn a_failed_attempt_schedules_the_next_one()        // Review Focus 4
fn a_second_disconnect_while_reconnecting_starts_nothing_new()   // Review Focus 5
fn a_disconnect_before_the_first_connect_is_ignored()            // Review Focus 5
fn connected_stops_retrying()
fn status_lines_match_the_spec()
// Status::LoggedIn("u1".into()).to_string() == "logged in as u1"; also Disconnected("x") → "disconnected: x"; Messages(3) → "messages: 3"
```

- [ ] **Step 2: Run them and confirm they fail.** Run: `cargo test --manifest-path examples/mobile/Cargo.toml`. Expected: FAIL, because the modules do not exist yet.
- [ ] **Step 3: Implement the crate.**
  - Choose the Bevy feature set by building the crate. Record the list and the reason for it in the report.
  - On Linux, enable `x11` and not `wayland`, so that the host build needs no system packages that Ubuntu runners lack.
  - The example is outside the workspace and cannot inherit its lints. It declares its own: `[lints.rust] unsafe_code = "forbid"`, `missing_docs = "warn"`, and `[lints.clippy] all = "warn"`.
- [ ] **Step 4: Run it on the desktop against the test server.**
  - Run: `docker compose -f tests/server/docker-compose.yml up -d --wait`, then `cargo run --manifest-path examples/mobile/Cargo.toml`.
  - Expected: the log shows status lines 1-5 in order.
  - Then restart the server container (`docker compose -f tests/server/docker-compose.yml restart nakama`). Expected: `disconnected: ...`, `reconnecting`, `reconnected`.
  - Paste the log lines into the report.
- [ ] **Step 5: Run the example's checks and the workspace checks** from Global Constraints. Expected: all pass. The workspace commands do not build the example.
- [ ] **Step 6: Commit** with `feat: add the mobile example app`.

### Task 5: The Android project and the emulator run

**Implementer:** `bevy-integrator`

**Files:**
- Create: `examples/mobile/android/**`, adapted from Bevy 0.20.1 `examples/mobile/android_example`, including `MainActivity.java`, the Gradle wrapper and `res/xml/network_security_config.xml`.
- Modify: `examples/mobile/README.md` (the Android section), `NOTICE`, `.gitignore` (`jniLibs/`, `build/`, `.gradle/`)

**Interfaces:**
- Consumes: the `nakama_mobile_example` cdylib from Task 4.
- Produces, for Task 7:
  - the build commands, which Task 7 copies into CI;
  - `cargo ndk -t arm64-v8a -t x86_64 --platform 31 -o examples/mobile/android/app/src/main/jniLibs build --manifest-path examples/mobile/Cargo.toml`;
  - then `./gradlew assembleDebug`, run in `examples/mobile/android`.
- Pinned values: the Android block of Global Constraints, verbatim.
- README phone instructions: the cleartext rule permits only local hosts. A USB phone reaches the computer's server through `adb reverse tcp:7350 tcp:7350` with `NAKAMA_HOST=127.0.0.1`. Spec ruling: this keeps the cleartext list at three hosts.

- [ ] **Step 1: Build the APK.**
  - Run the two Produces commands, with `JAVA_HOME=/usr/lib/jvm/java-21-openjdk` locally, because Gradle 8.6 does not run on the default JDK 22.
  - Expected: `app/build/outputs/apk/debug/app-debug.apk` exists, and `unzip -l` lists `lib/arm64-v8a/libnakama_mobile_example.so` and `lib/x86_64/libnakama_mobile_example.so`.
- [ ] **Step 2: Run it on the emulator** and record the spec §5.6 evidence in the report:
  1. Start the emulator with `emulator -avd nakama_api36`. Try `-gpu host` first, then `-gpu swiftshader_indirect`.
  2. Install the APK with `adb install -r`.
  3. Launch the app. Expected: logcat shows status lines 1-5. The report says whether the screen rendered.
  4. Send `KEYCODE_HOME`, wait 3 s, and relaunch. Expected: no disconnect.
  5. Background the app, then run `adb shell cmd connectivity airplane-mode enable`. Wait longer than two heartbeat intervals, then resume. Expected: `disconnected: <reason>`.
  6. Run `airplane-mode disable`. Expected: `reconnecting` → `reconnected`, back in the room.
  7. If airplane mode does not cut the connection to the host, restart the server container instead. Say which method was used.
- [ ] **Step 3: Write the README Android section,** with the exact commands for the emulator and for a phone, `adb logcat` filtering, and the Bevy attribution. Add the attribution to `NOTICE` as well.
- [ ] **Step 4: Run the example's checks.** Expected: all pass.
- [ ] **Step 5: Commit** with `feat: add the Android project for the mobile example`. Never commit `jniLibs/` or build outputs.

### Task 6: The iOS project

**Implementer:** `bevy-integrator`

**Files:**
- Create: `examples/mobile/ios/nakama_mobile_example.xcodeproj/**`, `examples/mobile/ios/build_rust_deps.sh`, `examples/mobile/ios/Info.plist`
- Modify: `examples/mobile/README.md` (the iOS section)

**Interfaces:**
- Consumes: the `nakama_mobile_example` bin from Task 4 (`src/main.rs`).
- Produces, for Task 7: a scheme named `nakama_mobile_example`, buildable with `xcodebuild -project examples/mobile/ios/nakama_mobile_example.xcodeproj -scheme nakama_mobile_example -configuration Debug -sdk iphonesimulator -derivedDataPath build CODE_SIGNING_ALLOWED=NO`.
- `build_rust_deps.sh` follows Bevy's script: it builds `--bin nakama_mobile_example` per `ARCHS`, then runs `lipo`. Because the project sits one level below the crate, it passes `--manifest-path "$SRCROOT/../Cargo.toml"`.
- Pinned values: the iOS block of Global Constraints, verbatim.

- [ ] **Step 1: Copy and rename** Bevy's project, script and plist. Every `bevy_mobile_example` and `org.bevyengine.example` occurrence is replaced (`grep -r` finds none), and the `ATS` key is added.
- [ ] **Step 2: Check what can be checked without a Mac.**
  - `bash -n examples/mobile/ios/build_rust_deps.sh` passes, and so does `shellcheck` if it is installed.
  - `python3 -c 'import plistlib,sys; plistlib.load(open(sys.argv[1],"rb"))' examples/mobile/ios/Info.plist` passes.
  - Expected: both pass. The report says that the Xcode build is verified only by CI (Task 7).
- [ ] **Step 3: Write the README iOS section,** covering the simulator via the `xcodebuild` line and a device via Xcode signing. State that iOS has only been built in CI.
- [ ] **Step 4: Commit** with `feat: add the iOS project for the mobile example`.

### Task 7: CI for the mobile builds

**Implementer:** `general-purpose`

**Files:**
- Modify: `.github/workflows/ci.yml`

**Interfaces:**
- Consumes: the Task 5 commands, the Task 6 `xcodebuild` line, and the example checks from Global Constraints.
- The `mobile-android` job adds:
  - `actions/setup-java` (temurin `17`);
  - `rustup target add aarch64-linux-android x86_64-linux-android`;
  - `cargo install --locked cargo-ndk --version ^4`;
  - the Task 5 APK build (`ANDROID_NDK_HOME="$ANDROID_NDK_LATEST_HOME"`);
  - `cargo ndk -t arm64-v8a build -p nakama-client --features platform-verifier`;
  - the example's fmt, clippy, test and deny checks.
- The `mobile-ios` job:
  - keeps `cargo build --target aarch64-apple-ios -p nakama-client -p bevy_nakama`;
  - adds `rustup target add aarch64-apple-ios-sim x86_64-apple-ios` and the Task 6 `xcodebuild` line.
- The desktop jobs are unchanged.

- [ ] **Step 1: Edit the workflow** as in Interfaces.
- [ ] **Step 2: Check locally.**
  - Run every Android step's command exactly as the workflow has it, except the `actions/*` steps.
  - Parse the workflow with any YAML parser that is available (`python3 -c 'import yaml'`, `yq`). If none is available, say so.
  - Expected: every command exits 0.
- [ ] **Step 3: Commit** with `ci: build the mobile example APK and iOS app`.
- [ ] **Step 4 (controller): push and iterate.**
  - The controller pushes `feat/mobile-5` and reads the CI result, as spec §7 allows.
  - Failures go back to this task's implementer through the fix loop, which may touch the Task 5 and Task 6 files.
  - The task is complete when `mobile-android` and `mobile-ios` are green.

### Task 8: Guide chapters and the core quickstart

**Implementer:** `nakama-porter`. It touches both crates, so it follows `bevy-nakama-integration` as a second skill.

**Files:**
- Create: `crates/bevy_nakama/src/guide.rs`, `crates/bevy_nakama/guide/{01-getting-started,02-sessions,03-realtime-socket,04-mobile,05-purchases,06-errors}.md`
- Modify: `crates/bevy_nakama/src/lib.rs` (`pub mod guide;`), `crates/nakama-client/src/lib.rs` (crate docs)

**Interfaces:**
- Each chapter is an empty `pub mod` carrying `#[doc = include_str!("../guide/NN-name.md")]`. `guide.rs` holds only modules and docs.
- Snippets are doctests. A snippet that needs a server is `no_run`, and none is `ignore`.
- Chapter content follows spec §5.5, verbatim:
  1. Getting started: the plugin, `ClientConfig`, a first login.
  2. Sessions: auto-refresh, `SessionRefreshed`, linking.
  3. The realtime socket: connect, matches, chat, parties, disconnect handling. Task 1 adds the write bound, Task 2 the watchdog, and Task 3 the 401 retry.
  4. Mobile: the example, `AppLifecycle` and reconnecting, TLS defaults against `platform-verifier`, cleartext for local servers only.
  5. Purchases and subscriptions: forwarding a store receipt, and `store` against `provider`. It restates only what the methods' rustdoc says and adds no server claims of its own.
  6. Errors and retries.
- A chapter claims a platform as verified only where the evidence exists:
  - Linux: tested;
  - the Android emulator: run in Task 5;
  - iOS: built in CI only.

- [ ] **Step 1: Write the chapters and the quickstart.**
- [ ] **Step 2: Run the doctests and docs.** Run: `cargo test --doc -p bevy_nakama -p nakama-client`, then `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`. Expected: all pass, and the guide appears under `bevy_nakama::guide`.
- [ ] **Step 3: Run the task-level checks.** Expected: all pass.
- [ ] **Step 4: Commit** with `docs: add guide chapters and the core quickstart`.

### Task 9: README, follow-ups and the definition of done

**Implementer:** `general-purpose`

**Files:**
- Modify: `README.md`, `docs/follow-ups.md`

**Interfaces:**
- **README:**
  - a "Mobile" section that links to `examples/mobile/README.md` and the mobile guide chapter;
  - a "Realtime socket" section (connect, events, reconnect);
  - two new compatibility table columns, "Android (min API)" `31` and "iOS (min)" `12.0`;
  - the TLS paragraph says what was verified where:
    - TLS: Linux;
    - Android: the emulator, against a local plain-HTTP server;
    - iOS: built in CI only.
- **`docs/follow-ups.md`:**
  - Remove the four "Phase 5 (mobile)" items that this phase ships: bounded writes, the watchdog, the 401 retry, and the `platform-verifier` CI build.
  - Replace the resume-ping item with: verified on the Android emulator; a real Android phone and an iOS device are still to be checked.
  - Remove "README realtime socket section" from the pre-release list.

- [ ] **Step 1: Edit the README and follow-ups** as in Interfaces.
- [ ] **Step 2: Run every command in `AGENTS.md` → Commands.** Expected: every command exits 0. Record each command's result in the report. Any command that could not run is listed as not run.
- [ ] **Step 3: Commit** with `docs: add mobile and realtime socket sections to the README`.
