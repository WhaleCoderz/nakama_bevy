# nakama_bevy

<!-- crates.io renders this file for both crates. Start links to repository files with `/`, so they resolve from the repository root there and on GitHub. `cargo xtask package` checks it. -->

An **unofficial** Nakama game-server client for [Bevy](https://bevy.org), made of two crates:

- `nakama-client`: a Bevy-free async client core.
- `bevy_nakama`: a thin Bevy plugin on top of it.

This project is not affiliated with or endorsed by Heroic Labs. "Nakama" is a trademark of Heroic Labs.

> **Pre-1.0.** The API can still change between 0.x releases. See [PARITY.md](/PARITY.md) for what is implemented.

## Platforms

Mobile (Android, iOS) and desktop (Linux, macOS, Windows). Web/WASM and a Satori client are on the roadmap, after everything else.

## Quickstart

```toml
[dependencies]
bevy = "0.20"
bevy_nakama = "0.1"
```

```rust,ignore
use bevy::prelude::*;
use bevy_nakama::prelude::*;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, NakamaPlugin::new(ClientConfig::default())))
        .add_systems(Startup, login)
        .run();
}

fn login(mut commands: Commands, nakama: Res<Nakama>) {
    commands
        .spawn_nakama_task(nakama.authenticate_device("my-device-id-0001", AuthOptions::default()))
        .observe(|done: On<NakamaTaskDone<Session>>| match &done.result {
            Ok(session) => info!("logged in as {}", session.user_id()),
            Err(e) => error!("login failed: {e}"),
        });
}
```

Requests run on Bevy's `IoTaskPool`, so the app needs `TaskPoolPlugin`. Both `DefaultPlugins` and `MinimalPlugins` include it.
`ClientConfig::default()` targets a local server (`127.0.0.1:7350`, key `defaultkey`, no SSL).
Device ids must be 10-128 characters.

A runnable headless version is in [`crates/bevy_nakama/examples/login.rs`](/crates/bevy_nakama/examples/login.rs).
With a local server running (`docker compose -f tests/server/docker-compose.yml up -d --build --wait`):

```sh
cargo run -p bevy_nakama --example login
```

## Compatibility

| bevy_nakama | nakama-client | Bevy | Nakama server | Android example (minSdk) | iOS example (deployment target) |
|-------------|---------------|------|---------------|--------------------------|---------------------------------|
| 0.1         | 0.1           | 0.20 | 3.42          | 31                       | 12.0                            |

The Android and iOS columns are the build minimums of the [mobile example](/examples/mobile/README.md), not tested ranges. Android has run only on an API 36 emulator, and iOS has never run (see [Mobile](#mobile)).

## TLS

By default the client uses rustls (`ring` provider) with bundled Mozilla root certificates (`webpki-roots`), so it needs no OS trust store and no platform setup.
What has been verified, by platform:

- Linux: TLS is tested.
- Android: the example app ran on the emulator (API 36, x86_64) against a local plain-HTTP server. TLS has not been exercised on Android.
- iOS: the example's Xcode project is built in CI only. It has never run.
- `platform-verifier`: CI builds it for `aarch64-linux-android`. It has never run on a device.

The optional `platform-verifier` feature of `nakama-client` uses the OS trust store through [rustls-platform-verifier](https://docs.rs/rustls-platform-verifier).
On Android the OS store is reached through the JVM: the app must include that crate's small Kotlin component in its Gradle build and call one of its `android::init_*` functions before the first HTTPS request. See its docs for the setup.

Plain `http://` and `ws://` (`use_ssl: false`) send the session token unencrypted. Android's network security config and iOS App Transport Security govern only the platform's own networking, and the Rust client opens its own sockets, so neither restricts or protects it. Use plain HTTP only for a local development server, and SSL for anything else. See the [mobile chapter](/crates/bevy_nakama/guide/04-mobile.md).

## Realtime socket

The plugin creates one realtime socket and keeps it in the `NakamaSocket` resource. Connect it once the player is logged in:

```rust,ignore
// `MySession` is your resource that holds the logged-in `Session`.
fn connect(mut commands: Commands, socket: Res<NakamaSocket>, session: Res<MySession>) {
    commands.spawn_nakama_task(socket.connect(&session.0, true));
}
```

- **Events:** each server push (match data, chat messages, party and presence changes, notifications) becomes a Bevy message, such as `MatchDataReceived` or `ChannelMessageReceived`. `SocketConnected` and `SocketDisconnected` report the connection itself.
- **Healthy connection:** a heartbeat and a bound on each frame write (close code 4001) notice a dead connection and report it as `SocketDisconnected`.
- **Stale session:** with `auto_refresh` on, the default, a connect refreshes an expiring session first, and a connect refused with a 401 refreshes the session and tries once more.
- **Reconnect:** the plugin never reconnects by itself. After `SocketDisconnected`, the game calls `socket.reconnect()` when it chooses, then joins its channels, matches and parties again.

The [realtime socket chapter](/crates/bevy_nakama/guide/03-realtime-socket.md) has the details and examples.

## Mobile

[`examples/mobile`](/examples/mobile/README.md) is a Bevy app for the desktop, Android (Gradle project, API 31 or later) and iOS (Xcode project, iOS 12.0 or later). It signs in, connects the socket, chats in a room and reconnects when the socket drops. On a resume from the background the plugin pings the socket, so a connection that died meanwhile is reported as `SocketDisconnected`.

What has been verified:

- Linux desktop: tested.
- Android emulator (API 36, x86_64), against a local plain-HTTP server: the full example flow, including a short background with no disconnect and an airplane-mode outage that showed `disconnected: ... (code 4001)`, then `reconnecting`, then `reconnected`.
- iOS: the Xcode project is built in CI only. It has never run.
- The `platform-verifier` feature is built for `aarch64-linux-android` in CI only and has never run on a device.
- A physical Android phone and an iOS device: not tested.

Use plain HTTP/WS only for a local development server and SSL for anything else (see [TLS](#tls)). The [mobile chapter](/crates/bevy_nakama/guide/04-mobile.md) covers the lifecycle, reconnecting and TLS.

## Testing

`cargo xtask itest` starts a Nakama 3.42 server in Docker, runs the integration tests and the [`login`](/crates/bevy_nakama/examples/login.rs), [`realtime_match`](/crates/bevy_nakama/examples/realtime_match.rs) and [`realtime_chat`](/crates/bevy_nakama/examples/realtime_chat.rs) examples against it, then tears it down.

## Contributing

See [CONTRIBUTING.md](/CONTRIBUTING.md). Participation is governed by the [Code of Conduct](/CODE_OF_CONDUCT.md). Report vulnerabilities as described in [SECURITY.md](/SECURITY.md).

## License

Licensed under either of MIT or Apache-2.0, at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE`.
