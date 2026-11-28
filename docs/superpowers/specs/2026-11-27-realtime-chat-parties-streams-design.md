# Phase 3b: realtime chat, parties and streams — design

- Status: draft for maintainer approval.
- Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` (§5.5, §5.8 item 3).
- Builds on: `docs/superpowers/specs/2026-11-27-realtime-socket-design.md` (phase 3a, merged).
- Server facts come from `heroiclabs/nakama@v3.42.0` and the pinned protos. They were read from source on 2026-11-27, and the live tests in §6.5 confirm them.

## 1. Intent

Phase 3b finishes realtime parity with Nakama 3.42. It covers chat, parties and streams in the core client and in Bevy. That is the 29 `Realtime` rows that 3a left open, plus the two REST endpoints a game needs to use chat and parties: chat history and the party listing.

The goal is the project's own: full Nakama 3.42 parity in a public Bevy crate, mobile first. 3a proved the realtime shape, so 3b reuses it unchanged. Each client message becomes a `Socket` method. Each server push becomes a `RealtimeEvent` variant, plus one Bevy message and one forwarder line.

## 2. Scope

### 2.1 PARITY rows (31)

| Area | Rows |
|---|---|
| Chat (realtime) | `channel`, `channel_join`, `channel_leave`, `channel_message`, `channel_message_ack`, `channel_message_send`, `channel_message_update`, `channel_message_remove`, `channel_presence_event` |
| Streams (realtime) | `stream_data`, `stream_presence_event` |
| Parties (realtime) | `party`, `party_create`, `party_join`, `party_leave`, `party_promote`, `party_leader`, `party_accept`, `party_remove`, `party_close`, `party_join_request_list`, `party_join_request`, `party_matchmaker_add`, `party_matchmaker_remove`, `party_matchmaker_ticket`, `party_data`, `party_data_send`, `party_presence_event`, `party_update` |
| REST (pulled forward from phase 4 by the maintainer) | `ListChannelMessages`, `ListParties` |

Every row ends `done`, with its Rust cell and its Test cell filled.

### 2.2 Also in 3b: the "Phase 3b" section of `docs/follow-ups.md`

Remove each item from that file when it ships.

- **Remove the item "redact party join tokens in Debug".** It was a mistake: no chat, party or stream message in the 3.42 proto carries a token. Only `MatchmakerMatched` and `MatchJoin` do, and 3a already redacts both.
- **Add tests** for the Bevy forwarder's `Lagged` warning and for `NakamaPlugin::with_socket_config`.
- **`realtime_match` example:** call `disconnect()` before `AppExit`, so the close frame does not race process exit.
- **`SocketTransport` close-contract rustdoc:** the stream half is dropped before the driver calls `poll_close` on the sink, not after.
- **Dev-dependency:** declare `tokio = "1.47"` in `nakama-client`'s dev-dependencies, because the driver tests use `poll_proceed`.
- **Pin the post-delete status in `tests/account.rs::delete_account_then_get_account_fails`.** It once got 401 instead of 404. Find out which status Nakama 3.42 returns right after an account is deleted, and assert that status. *Design call:* if the server returns either status depending on timing, the test accepts both, and a comment names the race.

### 2.3 Not in 3b

- **Left for phase 4:** every other REST endpoint, including `CreateGroup` and the rest of the group API. Group chat is tested through a test-server RPC instead (§6.5).
- **Never automatic:** rejoining channels or parties after a reconnect. The game decides, as it does for matches in 3a.
- **Not this crate's job:**
  - client-side chat history caching;
  - party state kept on the client. The game owns the `Party` snapshot it receives and applies the events to it.

## 3. Goals, non-goals, anti-goals

**Goals**
- **Chat.** A game can:
  - join and leave room, direct-message and group channels;
  - send, edit and delete chat messages;
  - receive messages and presence changes;
  - read a channel's history page by page.
- **Parties.** A game can:
  - create, find (list), join, leave and close a party;
  - handle join requests for a closed party;
  - promote and remove members, and update the party;
  - exchange party data;
  - matchmake as a party.
- **Streams.** A game receives the stream data and stream presence changes that server code sends it.
- All of this works in plain async Rust and in Bevy, the same way 3a does.
- Every request method takes every field of its 3.42 proto message. For example, `create_party` takes `label` and `hidden`, which nakama-cpp's `createParty(open, maxSize)` omits.

**Non-goals:** everything in §2.3.

**Anti-goals.** 3a's anti-goals all still apply:
- nothing blocks a frame;
- no token in `Debug`, logs or errors;
- no per-request code in `bevy_nakama`;
- no silently dropped events;
- no socket killed by an unknown frame.

3b adds two of its own:
- **A reply delivered as an event, or an event resolved as a reply.** Several message types travel both ways (§6.1), and only the `cid` decides which one a frame is.
- **A path parameter sent unencoded.** Channel ids carry user text (room names), so `ListChannelMessages` must percent-encode the id it puts in the URL path.

## 4. Constraints

- Every rule in `AGENTS.md` and every constraint in 3a §4 applies.
- **The 3a shape is binding:**
  - methods return `impl Future<Output = Result<T, Error>> + Send + use<>`;
  - frames leave in call order (3a fix A1);
  - replies are matched by `cid`, and pushes have no `cid`;
  - `RealtimeEvent` is `#[non_exhaustive]`;
  - the Bevy message types are newtypes around the core types;
  - systems that read network messages run every frame, and every new message's rustdoc says so.
- **No new token redaction is needed.** No chat, party or stream field is a credential. Chat content and party or stream data are user content and stay visible in `Debug`, as match data already does.
- **The REST client today has no path-parameter substitution.** `request::build_url` uses `Route.path` verbatim, and the generated path is `/v2/channel/{channelId}`. 3b adds a small expansion step that percent-encodes each value. `ListChannelMessages` is its first user.

## 5. Approaches considered

- **1. One plan and one branch in the 3a shape. The maintainer chose this.**
  - It adds the modules `socket/chat.rs` and `socket/party.rs`, the stream events, and the two REST methods through the existing route generator.
  - Live tests and a QA checkpoint run per area, and one final review covers the whole branch.
  - The shape is already proven, so the risk is in the server behaviour, not in the structure.
- **2. Two deliveries, chat and streams first, then parties.** Rejected. It gives smaller merges, but it doubles the QA and final-review cost for a shape that is already proven.
- **3. One generic Bevy message (`RealtimeEventReceived(RealtimeEvent)`) instead of one message per event.** Rejected:
  - it breaks the parent spec, §5.5: every realtime listener event is a Bevy message;
  - it is inconsistent with 3a;
  - it pushes a `match` over the whole enum into every game system.

## 6. Design (decided)

### 6.1 How replies and pushes split

The driver already treats a frame with a `cid` as a reply and a frame without one as a push. 3b relies on that. These types can arrive both ways:

| Type | As a reply (with the request's `cid`) | As a push (no `cid`) |
|---|---|---|
| `Party` | to `party_create`, the full snapshot | to the member who just joined. Leaves out `hidden` and `label` |
| `PartyJoinRequest` | to `party_join_request_list` | to the leader when someone asks to join a closed party |
| `PartyMatchmakerTicket` | to `party_matchmaker_add` (leader) | to every other member |
| `PartyClose` | it is also a client request, acknowledged with an empty envelope | to the whole party on close, or to the one member who was removed |
| `PartyUpdate` | it is also a client request, acknowledged with an empty envelope | to every member, the sender included |

**Empty acknowledgements.** The server answers these requests with an envelope that carries only the `cid`, so each one resolves to `()`:
- `party_join`, `party_leave`, `party_promote`, `party_accept`, `party_remove`, `party_close`;
- `party_matchmaker_remove`, `party_update`, `party_data_send`, `channel_leave`.

**`join_party` resolves before the snapshot.** It resolves to `()` for an open party and for a closed one alike. The snapshot arrives later as a `Party` event:
- at once, for an open party;
- after the leader accepts, for a closed one.

The rustdoc says so, with nakama-cpp's `joinParty` as the precedent: its success callback takes no argument.

**Chat delivery.** `channel_message_send`, `channel_message_update` and `channel_message_remove` resolve to `ChannelMessageAck`. The sender also receives its own message as a `ChannelMessage` event; the rustdoc states this so games do not render it twice. The event's `code` tells the kind:
- `0` for a new message;
- `1` for an edit;
- `2` for a removal, which carries content `{}`.

**A server quirk.** When persisting an update or a remove fails, Nakama sends the error and then also an ack with the same `cid`. The request resolves with the error. The late ack has an unknown `cid` and is ignored, as 3a already does. A unit test pins this.

### 6.2 Core: chat (`socket/chat.rs`)

| Method | Message | Resolves to |
|---|---|---|
| `join_chat(target, channel_type, persistence: Option<bool>, hidden: Option<bool>)` | `ChannelJoin` | `realtime::Channel` |
| `leave_chat(channel_id)` | `ChannelLeave` | `()` |
| `write_chat_message(channel_id, content)` | `ChannelMessageSend` | `realtime::ChannelMessageAck` |
| `update_chat_message(channel_id, message_id, content)` | `ChannelMessageUpdate` | `realtime::ChannelMessageAck` |
| `remove_chat_message(channel_id, message_id)` | `ChannelMessageRemove` | `realtime::ChannelMessageAck` |

- **`channel_type` is a typed enum, not a bare `i32`.** The variants are room, direct message and group. Whether it re-exports the generated `channel_join::Type` or wraps it is the builder's call.
- **`target`** is a room name, a user id for a direct message, or a group id.
- **`persistence` and `hidden` stay `Option`.** On the server, `None` means persisted and visible. A hidden member gets messages but appears in no presence list or presence event.
- **`content` must be a JSON object's text.** The server rejects anything else with `BadInput`. The client passes `content` through without checking and documents the rule, so the rule is not duplicated in the client.
- **Joining a direct-message channel** sends the other user a "wants to chat" notification if they are not in the channel. It arrives as 3a's `Notifications` event. The rustdoc mentions it.
- **Channel ids** have the form `{mode}.{subject}.{subcontext}.{label}`. Games treat them as opaque.

### 6.3 Core: parties (`socket/party.rs`)

| Method | Message | Resolves to | Leader only |
|---|---|---|---|
| `create_party(open, max_size, label, hidden)` | `PartyCreate` | `realtime::Party` | — |
| `join_party(party_id)` | `PartyJoin` | `()` | no |
| `leave_party(party_id)` | `PartyLeave` | `()` | no |
| `promote_party_member(party_id, presence)` | `PartyPromote` | `()` | yes |
| `accept_party_member(party_id, presence)` | `PartyAccept` | `()` | yes |
| `remove_party_member(party_id, presence)` | `PartyRemove` | `()` | yes |
| `close_party(party_id)` | `PartyClose` | `()` | yes |
| `list_party_join_requests(party_id)` | `PartyJoinRequestList` | `realtime::PartyJoinRequest` | yes |
| `add_matchmaker_party(party_id, min_count, max_count, query, string_properties, numeric_properties, count_multiple: Option<i32>)` | `PartyMatchmakerAdd` | `realtime::PartyMatchmakerTicket` | yes |
| `remove_matchmaker_party(party_id, ticket)` | `PartyMatchmakerRemove` | `()` | yes |
| `send_party_data(party_id, op_code, data)` | `PartyDataSend` | `()` | no, but the sender must be a member |
| `update_party(party_id, label, open, hidden)` | `PartyUpdate` | `()` | yes |

Each rule below goes in the rustdoc, because a game will otherwise trip over it:

- **`create_party`**
  - `max_size` is 0-256, and **0 makes every join fail with "party full".** The server has no default.
  - `label` is a JSON object's text of at most 2048 bytes. An empty label becomes `{}`.
  - In `PartyCreate`, `open = true` means joins are accepted automatically. The proto comment says the opposite, and the rustdoc follows the server.
- **`update_party`** replaces `open`, `hidden` and `label` together, so leaving out `open` closes the party. A hidden party with a non-empty label is rejected.
- **`add_matchmaker_party`** needs `min_count >= 2` and `max_count >= min_count`. `count_multiple` must divide both counts. An empty `query` means `*`.
  - *Design call:* its parameters come in the same order as 3a's `Socket::add_matchmaker` (counts, then query), not in nakama-cpp's order (query, then counts). Consistency inside the crate wins, and the PARITY cell still names `addMatchmakerParty`.
- **`remove_party_member` on a pending join request rejects it.** The requester gets no event. Their `join_party` already resolved to `()`, so the rustdoc warns that a rejected requester never sees a `Party` event.
- **Any membership change cancels the party's matchmaker tickets.** That covers join, leave, accept and remove.
- **`send_party_data` reaches every member except the sender.** Unlike match data, the server acknowledges it, so the call resolves on the ack and reports errors such as "party member not found".
- **`presence` arguments** must carry the member's `user_id`, `session_id` and `username`, as received in the party's presences.
- **Party ids** have the form `{uuid}.{node}`. Games treat them as opaque.
- **Party errors** arrive as `Error::Realtime` with `BadInput` and the server's text, for example `party leader only` or `party full`.

### 6.4 Core: events and REST

**New `RealtimeEvent` variants**, one per push. The builder names them; these names are suggestions:
- `ChannelMessage(api::ChannelMessage)`
- `ChannelPresence(realtime::ChannelPresenceEvent)`
- `StreamData(realtime::StreamData)`
- `StreamPresence(realtime::StreamPresenceEvent)`
- `Party(realtime::Party)`: you joined a party
- `PartyLeader(realtime::PartyLeader)`
- `PartyClose(realtime::PartyClose)`
- `PartyJoinRequest(realtime::PartyJoinRequest)`
- `PartyMatchmakerTicket(realtime::PartyMatchmakerTicket)`
- `PartyData(realtime::PartyData)`
- `PartyPresence(realtime::PartyPresenceEvent)`
- `PartyUpdate(realtime::PartyUpdate)`

Related changes:
- `from_push` maps each of these. The test that asserts a `ChannelMessage` is not an event today gets updated.
- `message_name` names the new reply types, so an unexpected reply never puts a payload in an error.

**Streams have no client requests.** Only server code puts a user in a stream (`StreamUserJoin`) and sends data to it (`StreamSend`). The `StreamData`/`StreamPresence` rustdoc says so, and it also says that `StreamData.sender` is empty when the server runtime sent the data.

**REST**, in `client/`, following the existing methods' shape:
- **`list_channel_messages(session, channel_id, limit: Option<i32>, forward: Option<bool>, cursor: Option<&str>) -> api::ChannelMessageList`** calls GET `/v2/channel/{channelId}`.
  - The channel id is percent-encoded into the path.
  - The rustdoc gives the server defaults: `limit` `None` returns **1** message, the range is 1-100, and `forward` `None` is `true` (oldest first).
  - Only persisted messages are listed.
  - A cursor must be reused with the same `forward` value.
- **`list_parties(session, limit: Option<i32>, open: Option<bool>, query: Option<&str>, cursor: Option<&str>) -> api::PartyList`** calls GET `/v2/party`.
  - The rustdoc gives the server's rules: `limit` defaults to 10 and ranges 1-100.
  - `query` searches the label JSON, with Bluge syntax.
  - Hidden parties are never listed.
  - The listing index refreshes about once a second (`party.label_update_interval_ms`), so a party created a moment ago may be missing.

### 6.5 Tests

**Unit tests** use the fake transport, with no network:
- every method encodes its message with every field;
- every reply maps to its type, and an unexpected reply gives the typed error with no payload;
- every push dispatches to its variant;
- each type that travels both ways (§6.1) is a reply with a `cid` and an event without one;
- the update/remove error-then-ack quirk resolves with the error and ignores the ack;
- both protocols round-trip every new message;
- the path expansion percent-encodes, for example a room channel id with a space and a non-ASCII label.

**Live tests** run against the test server, marked `#[ignore]`. nakama-cpp's `test_chat.cpp`, `test_parties.cpp` and `test_channelMessages.cpp` are the baseline, extended to every row.

- **Chat** (`tests/realtime_chat.rs`):
  - **Room.** Two users join one room and each sees the other's presence. A message arrives at both users, the sender included, and the ack fields are pinned. An edit arrives with `code` 1 and a removal with `code` 2. A leave raises a presence event.
  - **Hidden and persistence.** A hidden join raises no presence event. A message sent with `persistence = false` is delivered but missing from history.
  - **History.** `list_channel_messages` returns persisted messages in both directions and pages with the cursor. Its error cases are pinned: an empty id and an invalid id.
  - **Direct message.** Joining by user id works, and the other user gets the DM-request notification.
  - **Group.** A new `clientrpc.create_group` test RPC creates a group with the caller as a member, and joining by group id works.
  - **Errors.** Sending to a channel not joined is pinned to its realtime error.
- **Parties** (`tests/realtime_party.rs`):
  - **Open party.** A second user joins, the joiner gets a `Party` event, and both get presence events.
  - **Closed party.**
    - Joining pushes a `PartyJoinRequest` to the leader, which `list_party_join_requests` also returns.
    - Accepting gives the joiner a `Party` event.
    - Removing a member gives that member a `PartyClose`.
    - Rejecting a pending request with `remove_party_member` gives the requester no event within a bounded wait.
  - **Leadership.** Promoting pushes `PartyLeader`. A non-leader action is pinned to its error.
  - **Data and updates.** Party data reaches the other member but not the sender. `update_party` pushes `PartyUpdate` to everyone.
  - **Matchmaking.**
    - `add_matchmaker_party` returns a ticket and pushes it to the other member.
    - `remove_matchmaker_party` succeeds.
    - Two one-member parties with `min_count = max_count = 2` are matched, and `MatchmakerMatched` carries their party ids. This mirrors nakama-cpp's `test_rt_party_matchmaker`.
  - **Closing.** `close_party` pushes `PartyClose` to every member.
  - **Listing.** `list_parties` finds an open, non-hidden party by a label query, polling until a bounded deadline because of the index refresh. It never lists a hidden one.
- **Streams** (`tests/realtime_stream.rs`):
  - New test RPCs `clientrpc.stream_join` and `clientrpc.stream_send` put the calling session into a custom stream and send to it. The stream uses mode 100: modes 0-7 belong to status, chat, matches and parties and raise their own events instead.
  - The tests check:
    - a `StreamPresence` event when a second user joins;
    - a `StreamData` event with the data and `reliable` flag sent;
    - no presence event for a hidden join.
- **Also live:** one JSON round trip per area, while the suite as a whole runs on protobuf.
- **Bevy tests** run headless with `MinimalPlugins`:
  - the forwarder writes each new message type;
  - the `Lagged` warning and `with_socket_config` tests from §2.2.
- **Coverage:** `cargo xtask coverage` stays at least 80%.

### 6.6 Bevy: `bevy_nakama`

- **One new Bevy message per new event,** a newtype around the core type, with one line in the forwarder. The names follow 3a's suffix style (`…Received`, `…Changed`); the builder picks them. Suggestions:
  - `ChannelMessageReceived`, `ChannelPresenceChanged`;
  - `StreamDataReceived`, `StreamPresenceChanged`;
  - `PartyJoined`, `PartyLeaderChanged`, `PartyClosed`, `PartyJoinRequested`;
  - `PartyMatchmakerTicketReceived`, `PartyDataReceived`, `PartyPresenceChanged`, `PartyUpdated`.
- **Requests go through `spawn_nakama_task`,** as in 3a. `bevy_nakama` gains no per-request code.
- **The prelude** exports the new messages, and `tests/prelude.rs` lists them.

### 6.7 Example

`crates/bevy_nakama/examples/realtime_chat.rs` runs headless, the same way `realtime_match` does.

1. Two players authenticate and join one room. The room name is unique to each run.
2. Player one, on the plugin's socket, writes a message. Player two, on a core socket, receives it.
3. Both read it back with `list_channel_messages`.
4. Both disconnect, then the example exits with success.
5. Any error, or a 30 s timeout, exits with an error.

`cargo xtask itest` runs it after `realtime_match`.

## 7. Left to the builder

- **Names.** Choose type, method, variant and message names, and keep the nakama-cpp names in the rustdoc and in the PARITY cells. The names in §6 are suggestions, except where a table fixes the method's parameters.
- **The channel-type enum.** Decide whether it is the re-exported generated enum or a wrapper.
- **The path-expansion helper.** Choose its shape and its home (`client/request.rs` or the route table).
- **The forwarder's writers.** `SocketWriters` grows from 8 to 20 `MessageWriter`s. If that passes the `#[derive(SystemParam)]` field limit, group the writers, for example by chat, party and stream. Each event still takes one forwarder line.
- **Live checks to run, then document in the rustdoc.** Each one was read from server source but not yet run:
  - `party_data_send` with a `cid` gets its ack;
  - `party_leave` for a party the user is not in still acks;
  - the party's matchmaker tickets are dropped silently on a membership change;
  - the `persistence` and `hidden` behaviour described in §6.2.

  If the server contradicts §6, the live behaviour wins. Record the difference in the rustdoc and in the task report.
- **The order of the tasks,** keeping one QA checkpoint per area: chat, streams, parties.
