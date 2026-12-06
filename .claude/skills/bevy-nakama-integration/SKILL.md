---
name: bevy-nakama-integration
description: "How to add or change Bevy 0.20 integration in crates/bevy_nakama: bridging client futures to entity events, forwarding client broadcasts as Bevy messages, exposing the realtime socket to the ECS, handling the mobile app lifecycle, and testing headless without blocking frames. Use it whenever you touch crates/bevy_nakama, its examples or tests, or design how a Nakama feature should surface in Bevy. Not for adding Client methods or transports in nakama-client (use port-nakama-method)."
---

# Bevy Nakama integration

`bevy_nakama` is a thin plugin over `nakama-client`. It owns no Nakama logic. It moves results
and server events into the ECS, and it must never block a frame. Because the bridge is generic,
every new REST endpoint works in Bevy with no new plugin code. Keep it that way: per-endpoint
code here would be a second API to maintain, and `AGENTS.md` forbids it.

## 1. Verify Bevy 0.20 APIs before you use them

Bevy renames and reshapes APIs on every release, and most wrong code here comes from writing
0.15–0.19 code from memory. For each Bevy item you are not copying from this crate, confirm it
in the 0.20 source:

```sh
ls -d ~/.cargo/registry/src/*/bevy_*-0.20.*      # crate sources fetched by cargo
grep -rn "pub enum AppLifecycle" ~/.cargo/registry/src/*/bevy_window-0.20.*/src/
```

Or use the `library-docs` role from `.claude/skills/nakama-orchestrator/references/tools.md`.
Items this crate already relies on, all verified against 0.20:

| Need | 0.20 item | Where it is used |
|---|---|---|
| Per-request result | `#[derive(EntityEvent)]` + `commands.trigger(..)`, observed with `On<T>` | `src/task.rs` (`NakamaTaskDone<T>`) |
| Fan-out notification | `#[derive(Message)]`, `app.add_message::<T>()`, `MessageWriter` / `MessageReader` | `src/session_events.rs` (`SessionRefreshed`) |
| Off-frame work | `IoTaskPool::get().spawn(..)`, `bevy::tasks::futures::check_ready` | `src/task.rs` |
| Polling | systems in `PreUpdate`, so results are visible in `Update` of the same frame | `src/resource.rs` |
| Mobile lifecycle | `bevy::window::AppLifecycle` (a `Message`, needs the `bevy_window` feature) | phase 3 |

## 2. Pick the right ECS shape

- **One request, one answer:** use the generic bridge. The caller spawns a task entity with
  `commands.spawn_nakama_task(future)` and attaches `.observe(|done: On<NakamaTaskDone<T>>| ..)`.
  The plugin triggers the event, then despawns the entity. Add nothing per endpoint.
- **A stream the client broadcasts** (session refreshes, realtime events): use a `Message`.
  1. Hold the receiver (a tokio `broadcast::Receiver`) in a `Resource`.
  2. Drain it with `try_recv` in a `PreUpdate` system, and write one message per item.
  3. On `Lagged(n)`, log a `warn!` and carry on.
  4. Re-export the message type in `prelude`.
  `forward_session_refreshed` is the template.
- **Long-lived connection state** (the realtime socket): use a `Resource` that holds the
  handle, plus a state enum readable by systems, and Messages for transitions and server
  events. Connect and send go through `spawn_nakama_task` like any future.
- **Mobile background and foreground:** read `AppLifecycle` messages. Stop heartbeats or close
  the socket on suspend, and reconnect on resume. The client decides how (the reconnect
  policy). The plugin only maps lifecycle messages to client calls.

The core client must not learn about any of this. If a shape needs something new from the
client (a broadcast channel, a `Send + 'static` future), that is a `nakama-client` change for
`nakama-porter`.

## 3. Feature flags

`bevy` is declared with `default-features = false`, and only the features the plugin uses are
on (`std`, `async_executor`, `multi_threaded`, `bevy_log`). Add a feature only when a new item
needs it (for example `bevy_window` for `AppLifecycle`), and state why in the commit body.
Games compile this crate too, and every feature you turn on adds to their build.

## 4. Test headless, by frames

Copy the patterns in `tests/plugin.rs`:

- Build the app with `MinimalPlugins` and `NakamaPlugin::from_client(client)`, where the
  client wraps a `FakeHttpTransport` (`nakama_client::testing`). `MinimalPlugins` brings the
  `TaskPoolPlugin` that `IoTaskPool` needs.
- Drive it with `app.update()` in a bounded loop (`update_until`), and assert on observer
  output stored in a resource.
- For "does not block the frame", give the fake a delay (`with_delay`) and assert that many
  frames ran while the request was pending. Count frames; never measure wall-clock time.
- Cover these cases: error results, two concurrent tasks not getting mixed up, and a task whose
  entity was despawned early.

For a running example app, the `bevy-runtime-inspection` role (bevy_brp) can query the live
ECS once the example enables Bevy's `RemotePlugin`. That plugin is a dev and example concern
only, never a dependency of the library.

## 5. Finish

- Rustdoc on every public item, with a usage snippet for anything a game calls.
- If the feature is user-facing, add or extend an example under `examples/`. `cargo xtask
  itest` runs every example listed in `EXAMPLES` (`xtask/src/itest.rs`) against the test
  server, so add a new example there too.
- Run every command in `AGENTS.md` → Commands, then commit with a conventional subject.
