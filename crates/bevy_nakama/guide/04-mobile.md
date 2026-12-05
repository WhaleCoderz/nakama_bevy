Mobile: building for Android and iOS, the app lifecycle and reconnecting, TLS, and plain HTTP for
local servers only.

# What has been verified

| Platform | Status |
|---|---|
| Linux desktop | tested |
| Android emulator (API 36, x86_64) | the example app ran its full flow: sign-in, socket, chat room and messages. A short trip to the background caused no disconnect. An airplane-mode outage showed `disconnected: ... (code 4001)`, then `reconnecting`, then `reconnected`. |
| Android phone | not tested |
| iOS | the example's Xcode project is built in CI only. It has never run on a simulator or a device. |

# The example app

[`examples/mobile`](https://github.com/WhaleCoderz/nakama_bevy/tree/main/examples/mobile) in the
repository is a Bevy app that runs on the desktop, on Android and on iOS. It signs in with a
device id, connects the realtime socket, joins a chat room, writes to it every few seconds, and
reconnects when the socket drops. Each step is a status line on screen and in the log. Its README
lists the tools and the exact build commands for each platform.

- **The desktop:** it is a standalone crate outside the Cargo workspace, so run it with
  `cargo run --manifest-path examples/mobile/Cargo.toml`.
- **Android:** `android/` is a Gradle project with GameActivity, adapted from Bevy's Android
  example. `cargo ndk` builds the Rust library into the project, then `./gradlew assembleDebug`
  packages the APK. It needs Android 12 (API 31) or later.
- **iOS:** `ios/` is an Xcode project adapted from Bevy's mobile example, for iOS 12.0 or later.
  A build phase runs `cargo build` for each architecture Xcode asks for.

A phone has no shell to set variables in, so the app reads the server address when it is
**built**, from these environment variables:

| Variable | Default |
|---|---|
| `NAKAMA_HOST` | `10.0.2.2` on Android (the emulator's address for the computer it runs on), `127.0.0.1` elsewhere |
| `NAKAMA_PORT` | `7350` |
| `NAKAMA_SSL` | `false` |
| `NAKAMA_SERVER_KEY` | `defaultkey` |

Two settings in the example are worth copying to a Bevy game on Android:

- Bevy 0.20 enables no Android activity backend by default. The example turns on Bevy's
  `android-game-activity` feature to match its GameActivity project.
- Its `Cargo.toml` sets `[profile.dev] debug = "line-tables-only"` and
  `[profile.dev.package."*"] debug = false`. With full debug info, each of the example's Android
  libraries is over 1 GB.

The example also turns off wgpu's GPU object names, because the emulator's Vulkan driver crashes
on them in debug builds. A game built in debug for the emulator needs the same setting; see
`render_plugin` in the example's `src/lib.rs`.

# The app lifecycle

On a phone the operating system sends the app to the background and back. Bevy reports this with
[`AppLifecycle`] messages, and the plugin registers that message type.

The plugin reacts to one thing only: a resume. A resume is `WillResume` or `Running` after
`WillSuspend` or `Suspended`. On a resume, if the socket is connected, the plugin sends a
[`ping`](nakama_client::Socket::ping) and ignores its result. A connection that died in the
background then fails: its pong does not arrive in time (code 4000), or the network read or write
fails (code 4001). Either way the game gets [`SocketDisconnected`], as for any other drop.

Nothing else happens on its own:

- On a suspend the plugin only notes the state. It does not close the socket.
- It sends no message of its own on suspend or resume. Read [`AppLifecycle`] yourself if the game
  must react, for example to pause.
- It never reconnects. That is the game's decision.

`bevy_winit` 0.20 sends `Running` on a resume and never `WillResume`, and it also sends `Running`
at startup, which the plugin does not count as a resume.

# Reconnecting

The example's [`src/reconnect.rs`](https://github.com/WhaleCoderz/nakama_bevy/blob/main/examples/mobile/src/reconnect.rs)
is the pattern to copy:

1. On [`SocketDisconnected`], wait a fixed interval, 2 s in the example. Skip a disconnect the game
   made itself: `disconnect`, and dropping every handle to the socket, close it with code 1000
   (`close_code::NORMAL_CLOSURE`) and `remote: false`. A `disconnect` while the socket is already
   down, or still connecting, fails with `NotConnected` and emits no [`SocketDisconnected`]. A
   pending retry therefore keeps running. A game that can go offline on purpose must also stop its
   own retry, for example with a "wants online" flag.
2. Then call [`reconnect`](nakama_client::Socket::reconnect) through `spawn_nakama_task`. Run one
   attempt at a time: a second one would only get `AlreadyConnected`.
3. If the attempt fails, wait the interval again and retry, except in two cases, where you stop:
   - `SessionExpired`, or an `Api` error with status 401: the refresh token has expired, or the
     server rejected the refresh, as after `session_logout`. No retry can succeed; the player must
     sign in again.
   - `AlreadyConnected`: the socket is already connected or connecting. This is not a failure.
4. Once it succeeds, join again what the game needs. The example rejoins its chat room.

Measure the wait in `Time<Real>`. Virtual time counts at most 250 ms per frame, and the example,
which uses Bevy's mobile `WinitSettings`, runs about one frame a second while it is out of focus.

A small version of the same loop:

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::nakama_client::socket::close_code;
use bevy_nakama::prelude::*;
use std::time::Duration;

const RETRY_INTERVAL: Duration = Duration::from_secs(2);

/// How long the game has waited to retry, while the socket is down and no
/// attempt is in flight.
#[derive(Resource, Default)]
struct Retry(Option<Duration>);

/// Runs every frame, so no disconnect is missed.
fn on_disconnected(mut dropped: MessageReader<SocketDisconnected>, mut retry: ResMut<Retry>) {
    for SocketDisconnected(info) in dropped.read() {
        // The game closed the socket itself: nothing to reconnect.
        if !info.remote && info.code == close_code::NORMAL_CLOSURE {
            continue;
        }
        warn!("socket closed: {} (code {})", info.reason, info.code);
        retry.0 = Some(Duration::ZERO);
    }
}

fn retry_connect(
    time: Res<Time<Real>>,
    socket: Res<NakamaSocket>,
    mut retry: ResMut<Retry>,
    mut commands: Commands,
) {
    let Some(waited) = retry.0 else { return };
    let waited = waited + time.delta();
    if waited < RETRY_INTERVAL {
        retry.0 = Some(waited);
        return;
    }
    // One attempt at a time.
    retry.0 = None;
    commands
        .spawn_nakama_task(socket.reconnect())
        .observe(|done: On<NakamaTaskDone<()>>, mut retry: ResMut<Retry>| match &done.result {
            // Join again the channels, matches and parties the game needs.
            Ok(()) => info!("reconnected"),
            // The refresh token has expired, or the server rejected the
            // refresh: stop, the player must sign in again.
            Err(e @ (Error::SessionExpired | Error::Api { status: 401, .. })) => {
                warn!("session rejected: {e}")
            }
            // Another connect is in flight or done. Not a failure: stop.
            Err(Error::AlreadyConnected) => {}
            Err(e) => {
                warn!("reconnect failed: {e}");
                retry.0 = Some(Duration::ZERO);
            }
        });
}

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, NakamaPlugin::new(ClientConfig::default())))
        .init_resource::<Retry>()
        .add_systems(Update, (on_disconnected, retry_connect).chain())
        .run();
}
```

`reconnect` uses the session of the last `connect` and refreshes it first if it is about to
expire. So retries can succeed only while the refresh token is valid. After a long time in the
background both tokens may have expired, and `reconnect` fails with `SessionExpired`. A refresh
token the server no longer accepts, after `session_logout` for example, gives the refresh's own
error instead, an `Api` error with status 401. Either way the player must sign in again.

When the server refuses the connection, each attempt fails at once. When the server does not
answer at all, each attempt first waits out `connect_timeout`, 10 s by default.

# TLS

By default the client uses rustls 0.23 with the `ring` crypto provider, and checks server
certificates against the Mozilla root certificates bundled through `webpki-roots`. It needs no
OS trust store and no platform setup. The same TLS setup serves HTTPS and the socket's WSS.

The optional `platform-verifier` feature of `nakama-client` checks certificates with the
operating system's verifier instead, through
[rustls-platform-verifier](https://docs.rs/rustls-platform-verifier). To turn it on in a Bevy
game, add the client with the feature next to `bevy_nakama`. Cargo enables it for the copy
`bevy_nakama` uses too:

```toml
[dependencies]
bevy_nakama = "0.1"
nakama-client = { version = "0.1", features = ["platform-verifier"] }
```

On Android that verifier calls into the JVM. Its docs describe the extra setup: a small Kotlin
component in the Gradle build, and a call to one of its `android::init_*` functions before any
networking runs.

What has been verified for `platform-verifier`: CI builds `nakama-client` with the feature for
Android (`aarch64-linux-android`, with
`cargo ndk -t arm64-v8a build -p nakama-client --features platform-verifier`). It has never run
on a device, and the example app does not use it.

To use other TLS settings, set [`SocketConfig::tls`] for the socket, and build the client with
[`ReqwestTransport::new`] and [`Client::with_transport`], then pass it to
[`NakamaPlugin::from_client`].

# Plain HTTP for local servers only

With `use_ssl: false` the client uses `http://` and `ws://`, and nothing it sends is encrypted:
the session token travels in the `Authorization` header of every authenticated HTTP call, and in
the query string of the socket's URL.

Neither phone platform stops this, and neither one protects it:

- **Android's network security config** governs only the platform's own networking stack.
- **iOS App Transport Security** (ATS, for example `NSAllowsLocalNetworking`) governs only
  Apple's URL loading system.

The Rust client opens its own sockets, so neither one restricts it. A cleartext rule in either
place neither allows nor blocks this client's traffic. On the Android emulator, the example app
reached the test server over plain HTTP at an address its network security config does not list.

So use plain HTTP and WS only for a local development server. For any other server, set
`use_ssl: true` in [`ClientConfig`] (`NAKAMA_SSL=true` in the example). The example still ships a
network security config that allows cleartext to `10.0.2.2`, `127.0.0.1` and `localhost`, and
`NSAllowsLocalNetworking` on iOS. They govern the platform's own networking and state the intent;
they do not secure the Rust client.

Next: [Purchases and subscriptions](crate::guide::purchases).

[`AppLifecycle`]: https://docs.rs/bevy/0.20/bevy/window/enum.AppLifecycle.html
[`SocketDisconnected`]: crate::SocketDisconnected
[`NakamaPlugin::from_client`]: crate::NakamaPlugin::from_client
[`ClientConfig`]: nakama_client::ClientConfig
[`SocketConfig::tls`]: nakama_client::SocketConfig::tls
[`ReqwestTransport::new`]: nakama_client::transport::ReqwestTransport::new
[`Client::with_transport`]: nakama_client::Client::with_transport
