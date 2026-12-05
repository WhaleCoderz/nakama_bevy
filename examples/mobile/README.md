# Nakama mobile example

A Bevy app that uses `bevy_nakama` on Android, iOS and the desktop. It:

1. signs in with device authentication;
2. connects the realtime socket;
3. joins the chat room `mobile-example`;
4. writes a chat message about every 3 seconds and counts its own messages as they come back;
5. reconnects when the socket drops, and rejoins the room.

Each step is a status line, shown on screen and logged with `info!`:

```text
logging in
logged in as <user id>
socket connected
joined room mobile-example
messages: <n>
disconnected: <reason>
reconnecting
reconnected
```

When the app returns from the background, `bevy_nakama` pings the socket. A connection that died
in the background then shows up as `disconnected: ...`, and the app reconnects. Reconnecting is
the app's job, not the plugin's: see `src/reconnect.rs`.

The app waits about 2 seconds after a drop or a failed attempt, then tries again. When the server
refuses the connection, attempts come about every 2 seconds. When the server does not answer at
all, each attempt first waits out the client's connect timeout, 10 seconds by default. An attempt
refreshes an expiring session first, so retries can succeed only while the refresh token is still
valid. If the refresh token has expired, for example after a long time in the background, or the
server rejects it, the app stops retrying and logs `reconnect stopped: the session was rejected`.
It then needs a restart, which signs in again.

Each launch signs in with a new random device id, so each launch is a new account on the server.
A real game stores its device id and reuses it, so that the player keeps their account.

## Run it on the desktop

The app lives outside the Cargo workspace, with its own `Cargo.lock` and `target/` directory, so
`cargo run -p` cannot reach it. From the repository root:

```sh
docker compose -f tests/server/docker-compose.yml up -d --wait
cargo run --manifest-path examples/mobile/Cargo.toml
```

A window opens and shows the status lines. On Linux the app uses X11, which also works under
Wayland through XWayland.

To see a reconnect, restart the server while the app runs:

```sh
docker compose -f tests/server/docker-compose.yml restart nakama
```

The app shows `disconnected: ...`, then `reconnecting` about every 2 seconds while the server
refuses connections, then `reconnected` once it is back.

## Point the app at a server

The app reads the server address when it is **built**, not when it runs, because a phone has no
shell to set variables in. Set these in the environment of the build, and rebuild after changing
them:

| Variable | Default | Meaning |
|---|---|---|
| `NAKAMA_HOST` | `10.0.2.2` on Android, `127.0.0.1` elsewhere | the server's host name or IP address |
| `NAKAMA_PORT` | `7350` | the server's HTTP API port |
| `NAKAMA_SSL` | `false` | `true` for HTTPS and WSS |
| `NAKAMA_SERVER_KEY` | `defaultkey` | the server key |

`10.0.2.2` is the Android emulator's address for the computer it runs on, so the emulator reaches
a server on that computer with no setting. The test server in `tests/server` publishes its ports
on `127.0.0.1` only.

For example, to build for a server on another machine:

```sh
NAKAMA_HOST=192.168.1.20 cargo run --manifest-path examples/mobile/Cargo.toml
```

The defaults match the local test server, whose key `defaultkey` is public. A production server
uses SSL (`NAKAMA_SSL=true`) and its own server key.

## Run it on Android

`android/` is a Gradle project with GameActivity, adapted from Bevy's Android example. The app
needs Android 12 (API 31) or later. To build it you need:

- the Android SDK and NDK, with `ANDROID_HOME` and `ANDROID_NDK_HOME` set;
- the Rust targets: `rustup target add aarch64-linux-android x86_64-linux-android`;
- `cargo-ndk` 4: `cargo install cargo-ndk --locked --version ^4`;
- a JDK from 17 to 21: the Android build plugin needs 17, and Gradle 8.6 does not run on newer
  JDKs. Point `JAVA_HOME` at it.

### Build the APK

From the repository root:

```sh
cargo ndk -t arm64-v8a -t x86_64 --platform 31 -o examples/mobile/android/app/src/main/jniLibs build --manifest-path examples/mobile/Cargo.toml
(cd examples/mobile/android && ./gradlew assembleDebug)
```

`cargo ndk` builds `libnakama_mobile_example.so` for phones (`arm64-v8a`) and for the emulator
(`x86_64`), and puts it in `app/src/main/jniLibs`. Gradle packages it into
`app/build/outputs/apk/debug/app-debug.apk`, signed with Gradle's debug key. The first Gradle run
downloads Gradle and the Android build plugin.

The example's `Cargo.toml` keeps only line tables as debug info for the app and none for its
dependencies, because full debug info makes each library over 1 GB, and Gradle strips it only
when its own NDK version is installed.

### On the emulator

Use an emulator with an `x86_64` or an `arm64-v8a` system image: the APK holds both ABIs, and an
Apple Silicon Mac runs only `arm64-v8a` images. Only an `x86_64` API 36 image has been tried. From
the repository root, with the emulator running:

```sh
docker compose -f tests/server/docker-compose.yml up -d --wait
adb install -r examples/mobile/android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n io.github.whalecoderz.nakamaexample/.MainActivity
```

The emulator reaches the computer at `10.0.2.2`, the app's default host on Android, so the app
finds the test server with no setting.

The emulator's Vulkan driver crashes when wgpu names GPU objects, which wgpu does in debug
builds, so the app turns the names off (`render_plugin` in `src/lib.rs`). A game built in debug
for the emulator needs the same setting.

To see a reconnect, press Home, then turn on airplane mode:

```sh
adb shell cmd connectivity airplane-mode enable
```

Wait about 15 seconds and open the app again. It shows `disconnected: ...`, then `reconnecting`
about every 2 seconds. Then turn airplane mode off:

```sh
adb shell cmd connectivity airplane-mode disable
```

The app shows `reconnected`, back in the room, and the message count goes on. The `reconnecting`
lines can push `disconnected: ...` off the screen; logcat keeps it.

### On a phone

Turn on USB debugging on the phone and connect it. The test server listens on the computer's
`127.0.0.1` only, so forward the server's port to the phone over USB, and build the app for
`127.0.0.1`:

```sh
NAKAMA_HOST=127.0.0.1 cargo ndk -t arm64-v8a -t x86_64 --platform 31 -o examples/mobile/android/app/src/main/jniLibs build --manifest-path examples/mobile/Cargo.toml
(cd examples/mobile/android && ./gradlew assembleDebug)
adb reverse tcp:7350 tcp:7350
adb install -r examples/mobile/android/app/build/outputs/apk/debug/app-debug.apk
adb shell am start -n io.github.whalecoderz.nakamaexample/.MainActivity
```

The forward lasts until the phone disconnects. Rebuild without `NAKAMA_HOST` to go back to the
emulator. With more than one device attached, choose one with `adb -s <serial>`.

### Read the logs

The app's log lines, the status lines among them, are in logcat:

```sh
adb logcat --pid="$(adb shell pidof -s io.github.whalecoderz.nakamaexample)"
```

Run it after the app has started: the process id changes on each launch. Bevy writes each line
twice: once tagged with its source file and line, such as `event src/status.rs:82`, and once,
with terminal colours, tagged `RustStdoutStderr`. To see only the status lines:

```sh
adb logcat --pid="$(adb shell pidof -s io.github.whalecoderz.nakamaexample)" | grep src/status.rs
```

### Plain HTTP

The test server speaks plain HTTP and WS. Android blocks plain HTTP by default, and the app's
network security config, `android/app/src/main/res/xml/network_security_config.xml`, permits it
only for `10.0.2.2`, `127.0.0.1` and `localhost`.

Android applies the default and the config to Java networking only. The Rust client opens its own
sockets, which neither restricts: on the emulator, the app also reached the test server over
plain HTTP at another address. Do not rely on them to keep traffic encrypted. A production server
uses SSL (`NAKAMA_SSL=true`).

## Run it on iOS

`ios/` is an Xcode project adapted from Bevy's mobile example. It needs iOS 12.0 or later and a
Mac with Xcode. The bundle identifier is `io.github.whalecoderz.nakamaexample`, the same as the
Android application id. A build phase runs `ios/build_rust_deps.sh`, which calls `cargo build` for
each architecture Xcode asks for and joins the results with `lipo`. To build it you need:

- the Rust targets: `rustup target add aarch64-apple-ios-sim aarch64-apple-ios`, and
  `x86_64-apple-ios`, which a generic simulator build needs on any Mac, because Xcode also builds
  the x86_64 slice;
- Xcode with its command line tools.

iOS has only been built in CI. Nobody has run it on a simulator or a device yet.

### On the simulator

From `examples/mobile/ios`:

```sh
xcodebuild -project nakama_mobile_example.xcodeproj -scheme nakama_mobile_example \
  -configuration Debug -sdk iphonesimulator -derivedDataPath build CODE_SIGNING_ALLOWED=NO
```

This writes the app under `build/Build/Products/Debug-iphonesimulator/`. Boot a simulator first,
with `xcrun simctl boot "<device name>"` (`xcrun simctl list devices` lists the names) or by
opening Simulator.app. Then install and launch the app with
`xcrun simctl install booted <path to the .app>` and
`xcrun simctl launch booted io.github.whalecoderz.nakamaexample`. Or open the project in Xcode and
run the `nakama_mobile_example` scheme.

The simulator shares the Mac's network, so the default `NAKAMA_HOST` of `127.0.0.1` reaches a
server on the Mac.

### On a device

Open `ios/nakama_mobile_example.xcodeproj` in Xcode, choose your own team under Signing &
Capabilities, and run the `nakama_mobile_example` scheme on the device. The project holds no team
id and no provisioning profile. If the bundle identifier is taken for your team, change it in
Xcode.

A device cannot reach `127.0.0.1` on the Mac. Build with `NAKAMA_HOST` set to the Mac's address
on the local network, for example `192.168.1.20`. The build script runs `cargo` with the
environment it inherits, and Xcode started from the Dock, Spotlight or `open -a Xcode` does not
see your shell's variables, so the app would silently build with the `127.0.0.1` default. Pick one:

- Run `launchctl setenv NAKAMA_HOST 192.168.1.20`, then quit and relaunch Xcode. Undo it with
  `launchctl unsetenv NAKAMA_HOST`.
- Add a user-defined build setting `NAKAMA_HOST` on the target. Build settings are exported to the
  script phase. Do not commit it.
- Build with `xcodebuild` from a shell that has the variable, for example
  `NAKAMA_HOST=192.168.1.20 xcodebuild ...`, with a device `-sdk iphoneos` and your signing
  settings.

The scheme's Run, Environment Variables are read at run time only and do not help. On iOS 14 and
later, the first connection to a LAN address triggers the Local Network permission prompt, and the
connection fails until you allow it. This has not been tried on a device.

### Plain HTTP on iOS

`ios/Info.plist` sets `NSAppTransportSecurity` to `NSAllowsLocalNetworking`. App Transport
Security is Apple's rule for connections made by its URL loading system, and this setting lets
those connections use plain HTTP to local-network hosts. The Rust client opens its own sockets, so
ATS does not bind it, just as Android's network security config does not. Do not rely on the
setting to keep traffic encrypted. For any server that is not on your local network, use SSL
(`NAKAMA_SSL=true`).

## Troubleshooting

If the screen stays at `logging in`, or at `logged in as <user id>` without `socket connected`, the
first login or the first socket connect failed. The app shows no status line for that, so look in
the log for a line with `login failed:` or `socket connect failed:`. The log is the terminal on
the desktop, logcat on Android (the `adb logcat` command in [Read the logs](#read-the-logs),
without the `grep`), and the Xcode console on iOS. The usual causes:

- the server is not running: start it with
  `docker compose -f tests/server/docker-compose.yml up -d --wait`;
- the app was built with a wrong `NAKAMA_HOST`: the address is fixed when the app is built, so
  rebuild after you change it (see [Point the app at a server](#point-the-app-at-a-server));
- on an Android phone, the port is not forwarded: run `adb reverse tcp:7350 tcp:7350`;
- on iOS, the Local Network permission was denied: allow it for the app in the Settings app.

The app does not retry the first login or the first socket connect. Relaunch it after you fix the
cause.

## Credits

The app setup in `src/lib.rs` and `src/main.rs` follows Bevy's mobile example
([`examples/mobile`](https://github.com/bevyengine/bevy/tree/v0.20.1/examples/mobile) at v0.20.1),
by the Bevy contributors, under MIT OR Apache-2.0.

The Android project in `android/` is adapted from Bevy's
[`examples/mobile/android_example`](https://github.com/bevyengine/bevy/tree/v0.20.1/examples/mobile/android_example)
at v0.20.1, by the Bevy contributors, under MIT OR Apache-2.0: its Gradle files,
`AndroidManifest.xml` and `MainActivity.java`. The changes are the application id and library
name, the `x86_64` ABI for the emulator, the `INTERNET` permission, the network security config,
and no launcher icon or asset folders, because the app ships no assets.

The Gradle wrapper in `android/` (`gradlew`, `gradlew.bat` and `gradle/wrapper/gradle-wrapper.jar`)
came with Bevy's example, but it is by the Gradle authors, under the Apache License 2.0 only.

The iOS project in `ios/` is adapted from Bevy's
[`examples/mobile`](https://github.com/bevyengine/bevy/tree/v0.20.1/examples/mobile) at v0.20.1,
by the Bevy contributors, under MIT OR Apache-2.0: the Xcode project
(`bevy_mobile_example.xcodeproj`, with its shared scheme), `build_rust_deps.sh` and
`ios-src/Info.plist`. The changes are the names, the bundle identifier, the paths for a project one
level below the crate (`--manifest-path` in the script), no `assets` folder, and the
`NSAppTransportSecurity` key.
