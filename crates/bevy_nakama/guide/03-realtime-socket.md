The realtime socket: connect, play matches, chat, form parties, and handle disconnects.

# The socket resource

The plugin creates one realtime [`Socket`] from its client when it is added, and keeps it in the
[`NakamaSocket`] resource, which derefs to the socket. It is built from
[`SocketConfig::default`], or from the config you pass to
[`NakamaPlugin::with_socket_config`](crate::NakamaPlugin::with_socket_config):

| Field | Default | Meaning |
|---|---|---|
| `protocol` | `Protocol::Protobuf` | the wire format; `Protocol::Json` is the other |
| `heartbeat_interval` | `Some(5 s)` | the heartbeat; `None` turns it off (see below) |
| `request_timeout` | 15 s | the longest wait for a reply, and for each frame write |
| `connect_timeout` | 10 s | the longest wait for the connection to open |
| `event_capacity` | 256 | how many unread events the event channel holds |
| `tls` | `None` | the TLS settings for `wss`; `None` uses the crate's default |

Socket methods return futures like client methods do: run them with
[`spawn_nakama_task`](crate::NakamaCommandsExt::spawn_nakama_task). Frames leave in the order the
methods are called, not the order the futures are polled. Dropping a returned future does not
cancel a send that was already queued.

# Connect

Connect once the player is logged in. `true` makes the user appear online to their followers:

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::prelude::*;

fn on_logged_in(
    done: On<NakamaTaskDone<Session>>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
) {
    let Ok(session) = &done.result else { return };
    commands
        .spawn_nakama_task(socket.connect(session, true))
        .observe(|done: On<NakamaTaskDone<()>>| match &done.result {
            Ok(()) => info!("socket connected"),
            Err(e) => error!("socket connect failed: {e}"),
        });
}
```

The socket emits its connected event before the connect future resolves, and the plugin forwards
it as [`SocketConnected`]. A connect while the socket is connected or connecting fails with
[`Error::AlreadyConnected`].

The session token is checked when the socket connects, and the connect follows the session rules
of [the sessions chapter](crate::guide::sessions):

- With [`ClientConfig::auto_refresh`] on, a session about to expire is refreshed first.
- If Nakama still refuses the connection with 401, as when the device clock is wrong, the session
  is refreshed and the connect is tried once more. A second 401 is returned.
- There is no second try when `auto_refresh` is off, when the session has no refresh token, or
  right after the refresh before the connect.
- If the refresh token has expired too, the connect fails with [`Error::SessionExpired`], or with
  the refresh call's own error.
- Every refresh reaches the game as [`SessionRefreshed`], as HTTP refreshes do.

A refused connection is an [`Error::Api`] with the HTTP status. For a 401 its code is
`GrpcCode::Unauthenticated`.

# Server events

Each event the server pushes becomes a Bevy message. Systems that read them must run every frame:
a message lasts about two frames, and a system gated by a state or a run condition misses some.

| Message | Sent when |
|---|---|
| [`SocketConnected`], [`SocketDisconnected`] | the socket connected, or disconnected (with the reason) |
| [`SocketError`] | the server pushed an error that belongs to no request |
| [`MatchDataReceived`], [`MatchPresenceChanged`] | data arrived in a match, or users joined or left it |
| [`MatchmakerMatched`] | the matchmaker found a match |
| [`ChannelMessageReceived`], [`ChannelPresenceChanged`] | a chat message was posted, edited or removed, or users joined or left a channel |
| [`PartyJoined`], [`PartyPresenceChanged`], [`PartyDataReceived`] | the user joined a party, users joined or left it, or a member sent data |
| [`PartyLeaderChanged`], [`PartyUpdated`], [`PartyClosed`] | the party has a new leader, was updated, or was closed |
| [`PartyJoinRequested`], [`PartyMatchmakerTicketReceived`] | users asked to join a closed party, or the leader started matchmaking |
| [`NotificationsReceived`], [`StatusPresenceChanged`] | the user got notifications, or followed users changed status |
| [`StreamDataReceived`], [`StreamPresenceChanged`] | data or presences changed in a stream the server joined the user to |

The socket's event channel holds [`SocketConfig::event_capacity`] unread events. The plugin
reads it every frame, so it only falls behind if more events than that arrive between two frames.
It then logs a warning, and the oldest events are lost.

# Requests and replies

A socket request needs a connected socket:

- Before the connect finishes, and after the connection ends, a request fails at once with
  [`Error::NotConnected`].
- A request with no reply within `request_timeout` fails with [`Error::Timeout`].
- A request in flight when the connection ends fails with [`Error::Disconnected`].
- A server that answers with an error gives [`Error::Realtime`], with a `RealtimeErrorCode` and the
  server's message.

# Matches

[`create_match`](nakama_client::Socket::create_match) creates a match and returns it with its
`match_id`. Other players join it with [`join_match`](nakama_client::Socket::join_match).
[`send_match_data`](nakama_client::Socket::send_match_data) sends bytes with an op code. The
server does not answer match data, so its future resolves once the frame is written. An empty
`presences` delivers to everyone in the match.

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::nakama_client::realtime;
use bevy_nakama::prelude::*;

const OP_MOVE: i64 = 1;

fn create_match(commands: &mut Commands, socket: &NakamaSocket) {
    commands
        .spawn_nakama_task(socket.create_match(""))
        .observe(|done: On<NakamaTaskDone<realtime::Match>>| match &done.result {
            Ok(created) => info!("created match {}", created.match_id),
            Err(e) => error!("create_match failed: {e}"),
        });
}

fn send_move(commands: &mut Commands, socket: &NakamaSocket, match_id: &str, payload: &[u8]) {
    commands.spawn_nakama_task(socket.send_match_data(match_id, OP_MOVE, payload, &[], true));
}

/// Runs every frame, so no message is missed.
fn read_moves(mut data: MessageReader<MatchDataReceived>) {
    for MatchDataReceived(message) in data.read() {
        if message.op_code == OP_MOVE {
            info!("{} bytes in match {}", message.data.len(), message.match_id);
        }
    }
}
```

The matchmaker works the same way. [`add_matchmaker`](nakama_client::Socket::add_matchmaker)
returns a ticket that [`remove_matchmaker`](nakama_client::Socket::remove_matchmaker) can cancel,
and the result arrives as [`MatchmakerMatched`]. Its `id` holds either a match id, for
`join_match`, or a token, for [`join_match_by_token`](nakama_client::Socket::join_match_by_token).

# Chat

[`join_chat`](nakama_client::Socket::join_chat) joins a room by name, a direct-message channel by
user id, or a group channel by group id, and returns the channel with its `id`.
[`write_chat_message`](nakama_client::Socket::write_chat_message) sends to that `id`. The content
must be the text of a JSON object.

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::nakama_client::realtime;
use bevy_nakama::prelude::*;

fn join_lobby(commands: &mut Commands, socket: &NakamaSocket) {
    commands
        .spawn_nakama_task(socket.join_chat("lobby", ChannelType::Room, None, None))
        .observe(on_joined);
}

fn on_joined(
    done: On<NakamaTaskDone<realtime::Channel>>,
    socket: Res<NakamaSocket>,
    mut commands: Commands,
) {
    match &done.result {
        Ok(channel) => {
            let hello = socket.write_chat_message(&channel.id, r#"{"text":"hello"}"#);
            commands.spawn_nakama_task(hello);
        }
        Err(e) => error!("join_chat failed: {e}"),
    }
}

/// Runs every frame. The sender also receives its own messages.
fn show_chat(mut messages: MessageReader<ChannelMessageReceived>) {
    for ChannelMessageReceived(message) in messages.read() {
        info!("{}: {}", message.username, message.content);
    }
}
```

`None` for `persistence` and `hidden` leaves the flags unset, which the server treats as persisted
and visible. A [`ChannelMessageReceived`] has `code` 0 for a new message, 1 for an edit and 2 for a
removal.

# Parties

[`create_party`](nakama_client::Socket::create_party) takes `open`, `max_size`, a JSON `label` and
`hidden`. Always pass the size you want: the server has no default, and a `max_size` of 0 makes
every join fail with `party full`. With `open` set, joins are accepted at once. Without it, the
leader accepts each one with [`accept_party_member`](nakama_client::Socket::accept_party_member).

Members join with [`join_party`](nakama_client::Socket::join_party). Its future resolves before
the party's snapshot arrives as [`PartyJoined`], and other members' data and presence events can
arrive before the snapshot. Every member also receives its own join as a
[`PartyPresenceChanged`], although the snapshot already lists it.
[`send_party_data`](nakama_client::Socket::send_party_data) is acknowledged by the server, unlike
match data, so its future reports errors. Party errors arrive as [`Error::Realtime`] with
`BadInput` and the server's text.

# Keep the connection healthy

Three mechanisms notice a connection that has died without a close frame.

**The heartbeat.** When nothing has been sent or nothing has been received for a full
`heartbeat_interval`, the socket sends a ping. In other words, it measures the interval from the
older of the last send and the last receive, so a game that sends every frame but receives
nothing still gets pinged. If the pong does not arrive within the next interval, the socket
closes the connection with code 4000 and sends [`SocketDisconnected`]. A connection that goes
quiet and dies is reported within two intervals, unless a stalled write ends it first (see
bounded writes below).

While a request awaits its reply, no heartbeat ping goes out: the ping would wait behind that
request, and its late pong would look like a dead connection. The pending request fails at
`request_timeout` with [`Error::Timeout`] instead. A ping that was already sent still closes the
connection if its pong is late.

The interval is also how long any ping waits for its pong, so a value below the round-trip time
always closes the connection. `None` or a zero interval turns the heartbeat off. With the heartbeat
off, a ping, including the one the plugin sends on a resume, waits `request_timeout` for its pong.

**Bounded writes.** Each frame write is bounded by `request_timeout`. A write that runs out of
time, as when the other end stopped reading, ends the connection with code 4001 and the reason
`socket write timed out`, sends no close frame, and sends [`SocketDisconnected`]. Requests in
flight fail with [`Error::Disconnected`].

**On demand.** [`ping`](nakama_client::Socket::ping) checks the connection at once. The plugin
calls it when a mobile app returns from the background (see [the mobile
chapter](crate::guide::mobile)).

# Disconnects

[`SocketDisconnected`] carries a [`DisconnectInfo`]: the close `code`, the `reason`, and `remote`,
which is `true` when the server closed the connection and `false` when the client did.

| Code | `remote` | Why |
|---|---|---|
| any | `true` | the server closed the connection, with its own code and reason |
| 1000 | `false` | normal closure: the game called `disconnect`, or dropped every handle to the socket |
| 4000 | `false` | the heartbeat failed: a pong did not arrive in time (reason `Heartbeat failure`) |
| 4001 | `false` | the transport failed: a read or write error, the stream ended without a close frame, or a write timed out (reason `socket write timed out`) |

The constants are in [`close_code`](nakama_client::socket::close_code).

[`disconnect`](nakama_client::Socket::disconnect) closes the connection with code 1000. Requests
in flight fail with [`Error::Disconnected`]. The socket emits its disconnected event before the
`disconnect` future resolves, and the plugin forwards it as [`SocketDisconnected`]. The close frame
gets at most 1 s to go out, and the socket does not wait for the server's answer. Commands queued
before the disconnect are handled first: if one of their writes times out, the connection ends
with that write's 4001 instead of 1000. On a socket that is not connected, including one that is
still connecting, `disconnect` fails with [`Error::NotConnected`].

# Reconnect

The plugin never reconnects on its own: when and how often to try is the game's decision.
[`reconnect`](nakama_client::Socket::reconnect) connects again with the session and
`create_status` of the last `connect`, and refreshes the session first as `connect` does. It
fails with [`Error::NotConnected`] if `connect` never ran, and with [`Error::AlreadyConnected`]
while the socket is connected or connecting, so run one attempt at a time.

After a reconnect, join again the channels, matches and parties the game needs. [The mobile
chapter](crate::guide::mobile) shows the reconnect loop of the example app.

Next: [Mobile](crate::guide::mobile).

[`Socket`]: nakama_client::Socket
[`SocketConfig::default`]: nakama_client::SocketConfig::default
[`SocketConfig::event_capacity`]: nakama_client::SocketConfig::event_capacity
[`ClientConfig::auto_refresh`]: nakama_client::ClientConfig::auto_refresh
[`DisconnectInfo`]: nakama_client::DisconnectInfo
[`Error::AlreadyConnected`]: nakama_client::Error::AlreadyConnected
[`Error::NotConnected`]: nakama_client::Error::NotConnected
[`Error::Timeout`]: nakama_client::Error::Timeout
[`Error::Disconnected`]: nakama_client::Error::Disconnected
[`Error::Realtime`]: nakama_client::Error::Realtime
[`Error::Api`]: nakama_client::Error::Api
[`Error::SessionExpired`]: nakama_client::Error::SessionExpired
[`NakamaSocket`]: crate::NakamaSocket
[`SessionRefreshed`]: crate::SessionRefreshed
[`SocketConnected`]: crate::SocketConnected
[`SocketDisconnected`]: crate::SocketDisconnected
[`SocketError`]: crate::SocketError
[`MatchDataReceived`]: crate::MatchDataReceived
[`MatchPresenceChanged`]: crate::MatchPresenceChanged
[`MatchmakerMatched`]: crate::MatchmakerMatched
[`ChannelMessageReceived`]: crate::ChannelMessageReceived
[`ChannelPresenceChanged`]: crate::ChannelPresenceChanged
[`PartyJoined`]: crate::PartyJoined
[`PartyPresenceChanged`]: crate::PartyPresenceChanged
[`PartyDataReceived`]: crate::PartyDataReceived
[`PartyLeaderChanged`]: crate::PartyLeaderChanged
[`PartyUpdated`]: crate::PartyUpdated
[`PartyClosed`]: crate::PartyClosed
[`PartyJoinRequested`]: crate::PartyJoinRequested
[`PartyMatchmakerTicketReceived`]: crate::PartyMatchmakerTicketReceived
[`NotificationsReceived`]: crate::NotificationsReceived
[`StatusPresenceChanged`]: crate::StatusPresenceChanged
[`StreamDataReceived`]: crate::StreamDataReceived
[`StreamPresenceChanged`]: crate::StreamPresenceChanged
