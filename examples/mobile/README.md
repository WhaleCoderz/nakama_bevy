# Nakama mobile example

A Bevy app that uses `bevy_nakama` on Android, iOS and the desktop. It:

1. signs in with device authentication;
2. connects the realtime socket;
3. joins the chat room `mobile-example`;
4. writes a chat message every 3 seconds and counts its own messages as they come back;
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

The app shows `disconnected: ...`, then `reconnecting` every 2 seconds until the server is back,
then `reconnected`.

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

## Credits

The app setup in `src/lib.rs` and `src/main.rs` follows Bevy's mobile example
([`examples/mobile`](https://github.com/bevyengine/bevy/tree/v0.20.1/examples/mobile) at v0.20.1),
by the Bevy contributors, under MIT OR Apache-2.0.
