# nakama_bevy

An **unofficial** Nakama game-server client for [Bevy](https://bevy.org), made of two crates:

- `nakama-client`: a Bevy-free async client core.
- `bevy_nakama`: a thin Bevy plugin on top of it.

This project is not affiliated with or endorsed by Heroic Labs. "Nakama" is a trademark of Heroic Labs.

> **Work in progress.** Nothing here is published yet. See [PARITY.md](PARITY.md) for what is implemented.

## Platforms

Mobile (Android, iOS) and desktop (Linux, macOS, Windows). Web/WASM is on the roadmap, after everything else.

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

By default the client uses rustls (`ring` provider) with bundled Mozilla root certificates (`webpki-roots`), which works on every platform with no setup.

The optional `platform-verifier` feature of `nakama-client` uses the OS trust store through [rustls-platform-verifier](https://docs.rs/rustls-platform-verifier).
On Android the OS store is only reachable through Java, so the app must initialise that crate's JNI context before the first HTTPS request; see its docs for the setup.
Apps built on `NativeActivity` cannot provide that context the same way. nakama-cpp has a matching caveat.

## Testing

`cargo xtask itest` starts a Nakama 3.42 server in Docker, runs the integration tests and the login example against it, then tears it down.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Participation is governed by the [Code of Conduct](CODE_OF_CONDUCT.md). Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## License

Licensed under either of MIT or Apache-2.0, at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and `NOTICE`.
