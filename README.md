# nakama_bevy

An **unofficial** Nakama game-server client for [Bevy](https://bevy.org), made of two crates:

- `nakama-client`: a Bevy-free async client core.
- `bevy_nakama`: a thin Bevy plugin on top of it.

This project is not affiliated with or endorsed by Heroic Labs. "Nakama" is a trademark of Heroic Labs.

> **Work in progress.** Nothing here is published yet. See [PARITY.md](PARITY.md) for what is implemented.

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

A runnable headless version is in [`crates/bevy_nakama/examples/login.rs`](crates/bevy_nakama/examples/login.rs).
With a local server running (`docker compose -f tests/server/docker-compose.yml up -d --build --wait`):

```sh
cargo run -p bevy_nakama --example login
```

## Compatibility

| bevy_nakama | nakama-client | Bevy | Nakama server |
|-------------|---------------|------|---------------|
| 0.1         | 0.1           | 0.20 | 3.42          |

## TLS

By default the client uses rustls (`ring` provider) with bundled Mozilla root certificates (`webpki-roots`), so it needs no OS trust store and no platform setup.
So far it is tested on Linux only. CI cross-compiles it for Android and iOS, but it has not been tested on devices yet.

The optional `platform-verifier` feature of `nakama-client` uses the OS trust store through [rustls-platform-verifier](https://docs.rs/rustls-platform-verifier).
On Android the OS store is reached through the JVM: the app must include that crate's small Kotlin component in its Gradle build and call one of its `android::init_*` functions before the first HTTPS request. See its docs for the setup.

## Testing

`cargo xtask itest` starts a Nakama 3.42 server in Docker, runs the integration tests and the [`login`](crates/bevy_nakama/examples/login.rs), [`realtime_match`](crates/bevy_nakama/examples/realtime_match.rs) and [`realtime_chat`](crates/bevy_nakama/examples/realtime_chat.rs) examples against it, then tears it down.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Participation is governed by the [Code of Conduct](CODE_OF_CONDUCT.md). Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## License

Licensed under either of MIT or Apache-2.0, at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE`.
