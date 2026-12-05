# Phase 5: mobile examples, socket robustness and guides — design

- Status: approved by the maintainer on 2026-12-02.
- Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` (§1, §5.5 mobile background, §5.8 item 5, §6, §7.1, §7.3).
- Follow-ups in scope: `docs/follow-ups.md`, section "Phase 5 (mobile)".

## 1. Intent

The crate is for strangers to adopt from crates.io. The parent spec promises that it "works out of the box on Android, iOS ... including HTTPS/WSS". Every REST endpoint and realtime message is done (`PARITY.md` has no `todo` rows), but nothing has ever run on a phone. CI cross-compiles both mobile targets and runs nothing, and the README says "tested on Linux only".

This phase makes that promise checkable:
- a real mobile example app that a stranger can build and run;
- the socket fixes that matter when a phone sleeps, stalls or drifts its clock;
- guide-style docs that explain the crate to someone who has never seen it.

The maintainer wants the project finished soon, so this phase follows Bevy's own mobile template and adds nothing speculative.

## 2. Goals, non-goals, anti-goals

**Goals**

- **G1.** Add one runnable example app for Android and iOS. It logs in, connects the realtime socket, joins a chat room, shows its state on screen, and survives a trip to the background.
- **G2.** Verify the Android app on the local emulator (AVD `nakama_api36`, API 36, x86_64) against the Docker test server. The maintainer may repeat the check on a phone, which uses the arm64 build.
- **G3.** CI builds the Android APK and the iOS app (simulator, unsigned). Both stay build-only.
- **G4.** Fix the socket items from the "Phase 5 (mobile)" follow-ups:
  - bound each write;
  - add a receive-idle watchdog;
  - refresh the session and retry once after a 401 on connect;
  - make CI build `platform-verifier` for Android.
- **G5.** Add guide-style docs in rustdoc, plus README sections on mobile and the realtime socket and an updated compatibility table.

**Non-goals**

- The crates.io release. That stays the maintainer's decision.
- The API decisions listed under "Before the first crates.io release" in `docs/follow-ups.md`: `#[non_exhaustive]`, renaming `MatchmakerMatched`, and a typed `list_parties` cursor. A short later round handles them.
- Store SDK integration (StoreKit, Play Billing), app signing, and store publishing.
- Web/WASM and Satori, which belong to phase 6.
- A run on an iOS device or simulator. No Mac is available, so iOS is verified only by the CI build, and the iOS device check stays in `docs/follow-ups.md`.

**Anti-goals**, meaning a failure even if everything else works:

- The example needs Java or Kotlin code beyond Bevy's template, or any platform setup the README does not list.
- The example needs real credentials or a hosted server.
- `bevy_nakama` gains per-endpoint or per-platform code paths. The plugin stays generic.
- The desktop CI jobs need new system packages because of the example.

## 3. Constraints

- Everything in `AGENTS.md`:
  - `nakama-client` has no Bevy dependency, and `bevy_nakama` has no per-endpoint code;
  - rustls with `ring` and `webpki-roots`, with no `aws-lc`;
  - files of 200-400 lines (800 at most), functions under 50 lines;
  - the test comes first, and line coverage stays at or above 80%;
  - everything public is in English;
  - no push or publish without the maintainer's explicit go-ahead.
- `bevy_nakama` keeps Bevy with `default-features = false`. The example app may enable the Bevy features it needs to render: a window, UI text and the Android GameActivity.
- **No `unsafe`.** On Android, Bevy's `#[bevy_main]` attribute generates the exported entry point, and the workspace's `unsafe_code = "forbid"` may reject it. If it does, the example crate alone may relax that one lint, with a comment naming the generated entry point as the reason. Every other line stays free of `unsafe`. *(Controller's call; the maintainer can veto it.)*
- **Bevy files.** Bevy's mobile template (MIT OR Apache-2.0) may be copied and adapted, with attribution in the example's README and in `NOTICE`.
- `cargo deny check` must pass with the example's dependencies.
- **Cleartext HTTP.** The local test server speaks plain HTTP and WS, which Android 9+ and iOS block by default. The example allows cleartext only for the local test hosts:
  - Android: a network security config for `10.0.2.2`, `127.0.0.1` and `localhost`;
  - iOS: the App Transport Security local-networking exception.

  The docs say that production uses SSL.
- No secrets. The example uses the test server's default key (`defaultkey`), which is already public in `tests/server`.
- Private matters must never appear in any public file.

## 4. Approaches considered

**Mobile packaging.**
- *Chosen: mirror Bevy 0.20.1's `examples/mobile`.*
  - Android: `cargo ndk` builds the Rust library into `jniLibs`, and a Gradle project with GameActivity packages the APK.
  - iOS: an Xcode project runs a script that builds the Rust static library.
  - Why: Bevy users already know this layout, and Bevy's docs explain its tooling.
- *Rejected: `xbuild`.* It is installed locally, but Bevy does not document it, it is less maintained, and it would make this example the odd one out.
- *Rejected: `cargo-apk`.* It is deprecated and supports only NativeActivity.

**Guide docs.**
- *Chosen: rustdoc guides inside the crates.* docs.rs hosts them in step with each version, and doctests compile their snippets, so the guides cannot rot silently.
- *Rejected: an mdBook site.* It needs separate hosting and its snippets are not compiled.
- *Rejected: README only.* It is too long for one page and its snippets are not compiled either.

**Verification.**
- *Chosen: the emulator here, the phone optional, iOS through a CI build.* The maintainer chose real runnable apps over build-only examples ("A").

## 5. Design

### 5.1 Example layout

- **`examples/mobile/`**, a crate named `nakama_mobile_example` with `publish = false`.
  - A library with `crate-type = ["lib", "cdylib"]`, as in Bevy's template. The iOS script builds the static library the way Bevy's `build_rust_deps.sh` does.
  - A desktop `main`, so that `cargo run -p nakama_mobile_example` runs the same app in a window for quick iteration.
- **`examples/mobile/android/`**: a Gradle project adapted from Bevy's `android_example`, which uses GameActivity.
  - It sets the `INTERNET` permission and the cleartext network security config from §3.
  - It builds for the ABIs `arm64-v8a` (phone) and `x86_64` (emulator).
  - Its minimum SDK is whatever Bevy's template uses.
- **`examples/mobile/ios/`**: an Xcode project and build script adapted from Bevy's, with the ATS local-networking exception.
- **`examples/mobile/README.md`**: the exact build, install and run commands for the emulator, a phone and iOS; how to point the app at the server; and how to read the logs (`adb logcat`).
- **Workspace membership: excluded.** The example is listed in the root `Cargo.toml` `[workspace] exclude` and has its own `Cargo.lock`. *(Controller's call.)*
  - **Why:** as a member, Cargo's feature unification would pull its Bevy window, render and UI features into `cargo test --workspace`, clippy and coverage. That would put the desktop jobs at risk of needing new system packages.
  - **CI coverage:** the mobile jobs run `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo deny check` on it explicitly (§5.4).
  - Coverage never sees it, as with `xtask/`.

### 5.2 App behaviour

**What the screen shows.** One screen of status lines, plus the same lines through `info!`, so that `adb logcat` shows the same story as the screen:
1. `logging in`
2. `logged in as <user id>`
3. `socket connected`
4. `joined room <name>`
5. `messages: <n>`, counting a chat message the app sends to itself every few seconds
6. `disconnected: <reason>` / `reconnecting` / `reconnected`

**Account.** Device authentication with a random device id per launch, so each launch is a fresh test account. The example README says a real game persists the id.

**Background and foreground.** This uses the plugin's existing lifecycle support (`bevy_nakama::socket`, `ping_on_resume`).
- On resume, the plugin pings the socket.
- A dead socket arrives as `SocketDisconnected`.
- The app then reconnects, refreshing the session first if it has expired, and rejoins the room.
- Reconnecting is the app's decision, not the plugin's (parent spec §5.5).

**Server address.** It is read at build time with `option_env!`:
- `NAKAMA_HOST`: defaults to `10.0.2.2` on Android, which is the emulator's address for the host, and to `127.0.0.1` elsewhere;
- `NAKAMA_PORT`: defaults to `7350`;
- `NAKAMA_SSL`: defaults to `false`;
- `NAKAMA_SERVER_KEY`: defaults to `defaultkey`.

A phone on the LAN sets `NAKAMA_HOST` to the computer's address.

### 5.3 Socket robustness (`nakama-client`)

These are platform-neutral fixes. Each one is test-first with the fake socket transport, and pinned live where the test server allows it.

**a) Bounded writes.**
- Every socket write is bounded by `request_timeout`.
- When a write runs out, the socket closes with code 4001 (`TRANSPORT_ERROR`) and reports the disconnect.
- The unbounded command queue stays as it is, so frames still leave in call order. This bound is what caps the queue's memory while a write stalls.

**b) Receive-idle watchdog.**
- Today the heartbeat ping is driven by idleness. A game that streams match data is never idle, so a connection that dies silently mid-match goes unreported.
- After this change, a connection that has *received* nothing for `heartbeat_interval` gets a ping whatever the outgoing traffic. If no pong arrives, it is reported as a disconnect with the existing heartbeat-timeout code.
- `heartbeat_interval: None` still turns all of this off.

**c) 401 on connect.**
- When the socket connect is rejected with 401 and `auto_refresh` is on, the client refreshes the session once and retries the connect once. This is what HTTP bearer calls already do; mobile clock skew causes it.
- A second 401, or `auto_refresh` off, returns the error unchanged.
- The refreshed session reaches the app the same way HTTP refreshes do.

**d) CI for `platform-verifier`.** The Android CI job also builds `nakama-client` with the `platform-verifier` feature.

### 5.4 CI (build-only)

- **`mobile-android`**:
  - `cargo ndk -t arm64-v8a -t x86_64` into the Gradle project's `jniLibs`, then `./gradlew assembleDebug`;
  - also the `platform-verifier` build from §5.3 d.
- **`mobile-ios`** (macOS runner):
  - builds the Xcode project for the iOS simulator with `CODE_SIGNING_ALLOWED=NO`;
  - keeps the existing `cargo build --target aarch64-apple-ios`.
- **Desktop jobs**: unchanged.
- **The example's own checks**, run in the mobile jobs because it is outside the workspace: `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo deny check`.
- **Tool versions**: they track the runner images, as the existing jobs do (`ANDROID_NDK_LATEST_HOME`, the runner's Xcode). *(Controller's call.)*
  - Gradle, AGP, `compileSdk` and `minSdk` are pinned where Bevy's template pins them, in its Gradle files.
  - `cargo-ndk` is installed with `--locked` at major version 4.
  - The README's minimum Android API and iOS version come from those files.
- **Iterating on the new jobs**: see §7.

### 5.5 Guides and README

**Guides.** These are doc-only modules in `bevy_nakama`, for example `bevy_nakama::guide::*`. Their snippets are doctests, compiled and `no_run` where they need a server. Chapters:
1. Getting started: the plugin, `ClientConfig`, and a first login.
2. Authentication and sessions: auto-refresh, `session_refreshed`, linking.
3. The realtime socket: connect, matches, chat, parties, and disconnect handling.
4. Mobile:
   - building for Android and iOS (pointing to the example);
   - the app lifecycle and reconnecting;
   - TLS defaults against `platform-verifier`;
   - cleartext for local servers only.
5. Purchases and subscriptions: forwarding a store receipt, and `store` against `provider`.
6. Errors and retries.

`nakama-client` gets a short non-Bevy quickstart in its crate docs.

**README.**
- A "Mobile" section, linking to the example.
- A "Realtime socket" section. That moves it off the pre-release list.
- The compatibility table gains the minimum Android API and the iOS version the example targets.
- The TLS paragraph says what has been verified, and where.

**`docs/follow-ups.md`.**
- Remove the "Phase 5 (mobile)" items this phase ships.
- Keep the iOS device check, and the phone check if the maintainer has not done it.
- Remove the README socket item from the pre-release list.

### 5.6 Definition of done

- Every `AGENTS.md` command passes.
- The Android example is verified on the emulator, and the task report records the evidence. *(Controller's call.)*
  1. **Steps 1-5 of §5.2.** The logcat lines are the evidence. If Bevy cannot render on the emulator's GPU, logcat alone is accepted, because the app logs every status line through `info!`. The report says whether the screen rendered.
  2. **A short background.** `adb shell input keyevent KEYCODE_HOME`, then relaunch. The socket stays connected: the resume ping succeeds and no disconnect appears.
  3. **A lost network.** While the app is in the background, turn on airplane mode (`adb shell cmd connectivity airplane-mode enable`). Resume, and the app shows `disconnected: <reason>`. Turn airplane mode off, and it shows `reconnecting` → `reconnected`, rejoined to the room.
     - The app retries the reconnect every few seconds until it succeeds.
     - If airplane mode does not cut the emulator's connection to the host, restart the test server container instead (`docker compose -f tests/server/docker-compose.yml restart nakama`).
- The CI workflow changes cannot run locally. The macOS and Gradle CI jobs are unverified until the maintainer pushes, and the final report says so by name.

## 6. Left to the builder

- The exact UI layout, the chat room name, the message interval, and the reconnect retry interval.
- The Gradle and Xcode details, and the minimum SDK, all following Bevy's template.
- How the guides are split into files, and the module names.
- The internal names and constants of the watchdog and the bounded write, within §5.3. The watchdog reuses the existing pong wait.
- How the fake socket transport injects a 401 on connect.

## 7. Pushing to iterate on CI

The Gradle APK build and the Xcode simulator build can only be checked on GitHub Actions: there is no Mac, and the CI runner images differ from this machine.

**The maintainer's answer (2026-12-02): yes.**
- The feature branch `feat/mobile-5` may be pushed, so that its CI runs and the builder fixes it until the mobile jobs pass.
- `main` is never pushed under this permission. Merging and pushing `main` still need their own go-ahead.
- Only the controller pushes. Implementers commit locally, and the controller pushes the branch and reads the CI result.
- `gh` cannot see the private repository, so the maintainer relays the CI results, or the controller reads them through whatever access the maintainer grants.
