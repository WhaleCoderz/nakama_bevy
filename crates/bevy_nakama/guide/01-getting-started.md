Getting started: add the plugin, point it at a server, and log in.

# Add the crates

```toml
[dependencies]
bevy = "0.20"
bevy_nakama = "0.1"
```

`bevy_nakama` re-exports the client it is built on as [`bevy_nakama::nakama_client`], so the
whole client API (the `api` and `realtime` messages, `pbjson_types`, ...) is reachable without a
second dependency to keep in step. The [`prelude`] holds the types most games need.

You also need a Nakama 3.42 server. For local development, the repository's
[`tests/server`](https://github.com/WhaleCoderz/nakama_bevy/tree/main/tests/server) runs one in
Docker. It listens on `127.0.0.1:7350`, with the server key `defaultkey` and no SSL, which is
exactly what [`ClientConfig::default`] points at. From a clone of the repository:

```sh
docker compose -f tests/server/docker-compose.yml up -d --build --wait
```

# Add the plugin

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::prelude::*;

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, NakamaPlugin::new(ClientConfig::default())))
        .run();
}
```

[`NakamaPlugin`] adds:

- the [`Nakama`] resource, which derefs to the REST [`Client`];
- the [`NakamaSocket`] resource, which derefs to the realtime [`Socket`];
- the systems that deliver request results and server events into the ECS;
- the [`SessionRefreshed`] message and one Bevy message per realtime event.

Requests run on Bevy's `IoTaskPool`, so the app needs `TaskPoolPlugin`. Both `DefaultPlugins` and
`MinimalPlugins` include it. [`NakamaPlugin::new`] builds the client when the plugin is added,
and panics if the client cannot be created. To build the client yourself, for example with a
custom transport, use [`NakamaPlugin::from_client`].

# Configure the client

[`ClientConfig`] holds the server address and the client's timing:

| Field | Default | Meaning |
|---|---|---|
| `host` | `"127.0.0.1"` | the server's host name or IP address |
| `port` | `7350` | the port of the server's HTTP API |
| `use_ssl` | `false` | `https` and `wss` instead of `http` and `ws` |
| `server_key` | `"defaultkey"` | sent as HTTP Basic credentials by the authenticate and refresh calls |
| `timeout` | 10 s | the longest wait for each HTTP response |
| `auto_refresh` | `true` | refresh sessions automatically before authenticated calls |
| `auto_refresh_threshold` | 15 s | refresh a session whose token expires within this window |

`defaultkey` is Nakama's out-of-the-box server key, so it only suits a local server. The `Debug`
output of `ClientConfig` prints `server_key` as `<redacted>`. For a server on the internet, turn
SSL on and use that server's own key:

```rust
use bevy_nakama::prelude::*;

let config = ClientConfig {
    host: "nakama.example.com".to_owned(),
    port: 443,
    use_ssl: true,
    // Also set `server_key` to your server's `socket.server_key`.
    ..ClientConfig::default()
};
# let _ = config;
```

The realtime socket has its own [`SocketConfig`]. The plugin uses the default unless you pass one
with [`NakamaPlugin::with_socket_config`]. The [`realtime_socket`](crate::guide::realtime_socket)
chapter describes its fields.

# Log in

Every request method returns a future. Hand it to
[`spawn_nakama_task`](crate::NakamaCommandsExt::spawn_nakama_task), which polls it off the main
thread and returns the entity of the task. Observe [`NakamaTaskDone`] on that entity to get the
result:

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::prelude::*;

/// The player's session, kept for later calls.
#[derive(Resource)]
struct Player(Session);

fn login(mut commands: Commands, nakama: Res<Nakama>) {
    // A device id is 10-128 characters. Generate one per install, store it,
    // and reuse it, so that the player keeps their account.
    let device_id = "my-device-id-0001";
    commands
        .spawn_nakama_task(nakama.authenticate_device(device_id, AuthOptions::default()))
        .observe(on_logged_in);
}

fn on_logged_in(done: On<NakamaTaskDone<Session>>, mut commands: Commands) {
    match &done.result {
        Ok(session) => {
            info!("logged in as {}", session.user_id());
            commands.insert_resource(Player(session.clone()));
        }
        Err(e) => error!("login failed: {e}"),
    }
}

fn main() {
    App::new()
        .add_plugins((DefaultPlugins, NakamaPlugin::new(ClientConfig::default())))
        .add_systems(Startup, login)
        .run();
}
```

[`AuthOptions::default`] creates the account if it does not exist yet and lets the server pick a
username. The other `authenticate_*` methods (email, custom id, Apple, Google, Facebook, Game
Center, Steam, ...) work the same way.

The plugin triggers [`NakamaTaskDone`] once, then despawns the task entity. Nothing else sees the
result, so a task without an observer drops its result, error included. Each request has its own
entity, so two systems that start the same call never mix up their answers.

The next call takes the session. Start it from the observer, or later from any system that has
the session:

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::nakama_client::api::Account;
use bevy_nakama::prelude::*;

fn fetch_account(commands: &mut Commands, nakama: &Nakama, session: &Session) {
    commands
        .spawn_nakama_task(nakama.get_account(session))
        .observe(|done: On<NakamaTaskDone<Account>>| match &done.result {
            Ok(account) => {
                let username = account.user.as_ref().map_or("", |u| u.username.as_str());
                info!("username: {username}");
            }
            Err(e) => error!("get_account failed: {e}"),
        });
}
```

# When results arrive

The plugin's systems run in `PreUpdate`, in the [`NakamaSystems`] set. So systems in `Update` see a
result or a server event in the frame it arrives. A system you add to `PreUpdate` is sure to see
it in the same frame only when it is ordered `.after(NakamaSystems)`.

Server events, such as a chat message or a disconnect, arrive as Bevy messages. A Bevy message
lasts about two frames, so the systems that read them must run every frame and must not be gated
by states or run conditions.

A runnable version of this chapter, headless, is the
[`login`](https://github.com/WhaleCoderz/nakama_bevy/blob/main/crates/bevy_nakama/examples/login.rs)
example: `cargo run -p bevy_nakama --example login`, with the test server running.

# Without Bevy

The client works on its own, on any executor. See the [`nakama_client`] crate docs for a
quickstart without Bevy.

Next: [Sessions](crate::guide::sessions).

[`bevy_nakama::nakama_client`]: crate::nakama_client
[`nakama_client`]: crate::nakama_client
[`prelude`]: crate::prelude
[`Client`]: nakama_client::Client
[`Socket`]: nakama_client::Socket
[`ClientConfig`]: nakama_client::ClientConfig
[`ClientConfig::default`]: nakama_client::ClientConfig::default
[`SocketConfig`]: nakama_client::SocketConfig
[`AuthOptions::default`]: nakama_client::AuthOptions::default
[`NakamaPlugin`]: crate::NakamaPlugin
[`NakamaPlugin::new`]: crate::NakamaPlugin::new
[`NakamaPlugin::from_client`]: crate::NakamaPlugin::from_client
[`NakamaPlugin::with_socket_config`]: crate::NakamaPlugin::with_socket_config
[`Nakama`]: crate::Nakama
[`NakamaSocket`]: crate::NakamaSocket
[`NakamaTaskDone`]: crate::NakamaTaskDone
[`NakamaSystems`]: crate::NakamaSystems
[`SessionRefreshed`]: crate::SessionRefreshed
