# Phase 4 data half: storage, leaderboards, tournaments, RPC and the rest — design

- Status: approved by the maintainer on 2026-11-28.
- Parent spec: `docs/superpowers/specs/2026-11-26-nakama-bevy-design.md` (§2.1, §5.8 item 4).
- Previous phase and format precedent: `docs/superpowers/specs/2026-11-28-social-friends-groups-notifications-design.md` (phase 4a, merged). That spec already names this scope in its §2.3.
- Server facts come from `heroiclabs/nakama@v3.42.0`, the pinned protos and `proto/apigrpc.swagger.json`. Facts marked *confirm live* come from reading the source, and the live tests in §6.9 must pin them.

## 1. Intent

Phase 4a brought the social endpoints to parity. This phase finishes the REST API, except for purchases.

What it adds:
- cloud storage for player data;
- leaderboards and tournaments;
- server RPC calls over HTTP;
- analytics events;
- matchmaker statistics;
- match listing.

Once it ships, only the 11 purchase and subscription rows of phase 4b remain `todo`.

The maintainer decided two questions of API shape during design:
- **RPC.** RPC can be called with a user session or with the server's HTTP key, as in nakama-cpp. The key is a server secret, so it gets a type that never prints it.
- **Long lists.** A list method with many optional parameters takes the generated proto request struct, so swapped arguments of the same type no longer compile. `list_groups` from 4a moves to the same shape. The crate is unpublished, so the move breaks no user.

## 2. Scope

### 2.1 PARITY rows (18)

| Area | Rows |
|---|---|
| Storage (4) | `WriteStorageObjects`, `ReadStorageObjects`, `ListStorageObjects`, `DeleteStorageObjects` |
| Leaderboards (4) | `WriteLeaderboardRecord`, `ListLeaderboardRecords`, `ListLeaderboardRecordsAroundOwner`, `DeleteLeaderboardRecord` |
| Tournaments (6) | `JoinTournament`, `ListTournaments`, `WriteTournamentRecord`, `ListTournamentRecords`, `ListTournamentRecordsAroundOwner`, `DeleteTournamentRecord` |
| Other (4) | `Event`, `GetMatchmakerStats`, `ListMatches`, `RpcFunc` |

Every row ends `done`, with its Rust cell and its Test cell filled.

The swagger has twin routes for three of these rows. One `PARITY.md` row covers each pair, and each method uses one route of the pair:

| Row | Route used | Twin not used |
|---|---|---|
| `ListStorageObjects` | `GET /v2/storage/{collection}`, with `user_id` in the query | `GET /v2/storage/{collection}/{userId}` |
| `WriteTournamentRecord` | `PUT /v2/tournament/{tournamentId}` | the `POST` twin |
| `RpcFunc` | `POST /v2/rpc/{id}`, with the payload in the body | the `GET` twin, which puts the payload in the query |

### 2.2 Also in this phase

- **`list_groups` takes `api::ListGroupsRequest` (§6.2).** This changes 4a's six positional `Option`s. Its unit and live tests move with it.
- **A test RPC that creates leaderboards.** Add `clientrpc.create_leaderboard` to `tests/server/main.go`, next to the existing `clientrpc.create_tournament` (§6.9).
- **Close two follow-ups** in `docs/follow-ups.md` once their parts ship:
  - the `RpcFunc` auth item under "Phase 4", when §6.7 ships;
  - the `list_groups` filter-struct item under "Before the first crates.io release", when §6.2 ships.

### 2.3 Not in this phase

- **Phase 4b:** purchases and subscriptions.
- **Nakama's `unwrap` RPC mode.** The server accepts `?unwrap` to send and receive a raw body, but that mode is not in the 3.42 swagger contract.
- **Extra query parameters forwarded to an RPC.** Same reason as `unwrap`.
- **A serde layer over storage values and RPC payloads (§5 C).**
- **Any per-endpoint Bevy code (§6.10).**

## 3. Goals, non-goals, anti-goals

**Goals**
- **Storage.** A game can write, read, list and delete storage objects, with versions for optimistic concurrency and with typed read and write permissions.
- **Leaderboards.** A game can submit a score with each operator, list records filtered by owner, list the records around an owner, and delete its own record.
- **Tournaments.** A game can list tournaments by category and time window, join one, submit a score, list records, list the records around an owner, and delete its own record.
- **RPC.**
  - A game calls a server function with its session.
  - A server or tool calls a server function with the HTTP key and no session.
- **Event, matchmaker stats and match listing** work, with every 3.42 request field.
- Every method takes every field of its 3.42 proto request (parent spec §2.1).

**Non-goals:** everything in §2.3.

**Anti-goals**
- **The HTTP key in `Debug` output, logs, an error message or a URL.** The key gives anyone who holds it server-level access to every RPC.
- **Silently swapped arguments.** For example, `category_start` and `start_time` are both `Option<u32>`. This is the reason for §6.2.
- **Losing the difference between "not sent" and zero.** As in 4a, `None` means "not sent". A `Some(0)` or `Some(false)` is sent.
- **A path parameter sent unencoded.** Leaderboard, tournament, owner, collection and RPC ids go into URL paths through `expand_path`.

## 4. Constraints

- **Every rule in `AGENTS.md` applies, and so does 4a's method shape (4a spec §6.2):**
  - methods return `impl Future<Output = Result<T, Error>> + Send + use<>`;
  - authenticated calls go through the existing bearer helpers, so they refresh tokens and retry once after a 401;
  - query keys use proto names, in field order;
  - endpoints that return `google.protobuf.Empty` resolve to `()`.
- **Never edit `crates/nakama-client/src/generated/`.**
- **The HTTP key travels only in the `Authorization` header.** Never put it in the `http_key` query parameter.
  - The 3.42 server accepts the key as the user name of HTTP Basic auth (`server/api_rpc.go:68-79`).
  - The URL is not safe for a secret. `HttpRequest`'s `Debug` prints the full URL and redacts only `Authorization` (`src/transport/mod.rs`). reqwest error messages include the URL, and server access logs record it.

## 5. Approaches considered

**RPC authentication** (decided by the maintainer)
- **A. A session method and an HTTP-key method, as in nakama-cpp. Chosen.**
  - nakama-cpp has `rpc(session, id, payload)` and `rpc(http_key, id, payload)`.
  - The key path serves dedicated servers and tools, which call RPCs without a user. A Bevy dedicated server is a real case for this crate.
  - The protection comes from the key's type and the docs (§6.7), not from leaving the method out.
- **B. Session only.** Rejected. It is simpler and harder to misuse, but a server program could not call an RPC without a user session.

**Long parameter lists** (decided by the maintainer)
- **A. Take the generated proto request struct when a list has more than three optional fields. Chosen.**
  - Callers name each field and leave the rest to `..Default::default()`.
  - It adds no new types.
  - It matches the "every proto field" rule by construction.
  - 4a's `create_group` and phase 2's `update_account` already take a generated struct.
- **B. Positional `Option`s, as in 4a's `list_groups` and nakama-cpp.** Rejected. With four `Option<u32>` in `list_tournaments` and three `Option<i32>` in `list_matches`, a swap compiles silently.
- **C. Hand-written filter structs.** Rejected. They would duplicate the proto types and drift from them.

**Storage values and RPC payloads** (my call)
- **A. Keep them as JSON text (`String` / `&str`), as in the proto and nakama-cpp. Chosen.**
- **B. Typed values through serde (`T: Serialize`).** Rejected for now. It adds a second encoding path for every value. A game can call `serde_json::to_string` itself, and a helper can be added later without breaking the API.

**Scope** (my call). One phase with all 18 rows. Phase 4a shipped 22 rows with QA after each area, and this phase follows the same rhythm.

## 6. Design (decided)

### 6.1 Method list

Unless stated otherwise, every method takes `&self, session: &Session` first.

| Method | Other parameters | Resolves to |
|---|---|---|
| `write_storage_objects` | `objects: Vec<api::WriteStorageObject>` | `api::StorageObjectAcks` |
| `read_storage_objects` | `object_ids: Vec<api::ReadStorageObjectId>` | `api::StorageObjects` |
| `list_storage_objects` | `collection: &str, user_id: Option<&str>, limit: Option<i32>, cursor: Option<&str>` | `api::StorageObjectList` |
| `delete_storage_objects` | `object_ids: Vec<api::DeleteStorageObjectId>` | `()` |
| `write_leaderboard_record` | `leaderboard_id: &str, record: api::write_leaderboard_record_request::LeaderboardRecordWrite` | `api::LeaderboardRecord` |
| `list_leaderboard_records` | `request: api::ListLeaderboardRecordsRequest` | `api::LeaderboardRecordList` |
| `list_leaderboard_records_around_owner` | `leaderboard_id: &str, owner_id: &str, limit: Option<u32>, expiry: Option<i64>, cursor: Option<&str>` | `api::LeaderboardRecordList` |
| `delete_leaderboard_record` | `leaderboard_id: &str` | `()` |
| `join_tournament` | `tournament_id: &str` | `()` |
| `list_tournaments` | `request: api::ListTournamentsRequest` | `api::TournamentList` |
| `write_tournament_record` | `tournament_id: &str, record: api::write_tournament_record_request::TournamentRecordWrite` | `api::LeaderboardRecord` |
| `list_tournament_records` | `request: api::ListTournamentRecordsRequest` | `api::TournamentRecordList` |
| `list_tournament_records_around_owner` | `tournament_id: &str, owner_id: &str, limit: Option<u32>, expiry: Option<i64>, cursor: Option<&str>` | `api::TournamentRecordList` |
| `delete_tournament_record` | `tournament_id: &str` | `()` |
| `event` | `event: api::Event` | `()` |
| `get_matchmaker_stats` | none | `api::MatchmakerStats` |
| `list_matches` | `request: api::ListMatchesRequest` | `api::MatchList` |
| `rpc` | `id: &str, payload: Option<&str>` | `api::Rpc` |
| `rpc_with_http_key` | `http_key: &HttpKey, id: &str, payload: Option<&str>`, **with no session** | `api::Rpc` |
| `list_groups` (changed) | `request: api::ListGroupsRequest` | `api::GroupList` |

The builder must check the parameter types in this table against the generated types. The generated type wins, for example where a proto field is `UInt32Value` and the table says `u32`. The same holds for the exact paths of nested types such as `LeaderboardRecordWrite`.

The rustdoc of each method names its nakama-cpp counterpart, or "nakama-cpp has no counterpart".

### 6.2 Request structs for long lists

**The rule.** A method whose request has more than three optional query fields takes the generated request struct. These are `list_groups`, `list_tournaments`, `list_matches`, `list_leaderboard_records` and `list_tournament_records`. Every other method keeps the 4a shape, with positional `&str`, `&[&str]` and `Option<T>` arguments.

**Sending the struct.** The method reads the struct and builds the path and the query from it:
- **Path fields** (`leaderboard_id`, `tournament_id`) are percent-encoded into the path with `expand_path`. They are not sent as query keys.
- **An empty `String` or `Vec` sends no key.** A repeated field such as `owner_ids` sends one key per element.
- **A `None` sends no key, and a `Some(v)` is always sent,** including `Some(0)` and `Some(false)`.
- **Keys use the proto field names, in field order,** as in 4a.

**Migrating `list_groups`.** The new `list_groups` must send exactly the query the old one did for the same filters. One change follows from the struct: the struct's `name` and `lang_tag` are `String`, so an empty name is "not sent". With the old `Option<&str>`, `Some("")` sent an empty key.
- Check what the 3.42 server does with an empty `name` or `lang_tag` key (*confirm live*). If it treats the empty key as "no filter", the change is invisible to games; record that fact in the rustdoc. If it does not, write the difference into the rustdoc.
- The rustdoc keeps every rule 4a pinned: the filter combinations, the order, the paging caveats and the error codes.

### 6.3 Storage (`client/storage.rs`)

**Writes.** `write_storage_objects` sends `{"objects": [...]}` with `PUT /v2/storage`.
- The `value` must be a JSON object. A JSON array or scalar is rejected (*confirm live*: the status and the message).
- `version`:
  - empty means "write unconditionally";
  - a version string means "write only if the stored object still has this version";
  - `"*"` means "write only if no object exists yet".

  Pin both conflict answers live: the status, the gRPC code and the message.
- The response holds the new versions as `StorageObjectAcks`.

**Typed permissions.** Permissions get typed enums:
- `StoragePermissionRead`: `NoRead = 0`, `OwnerRead = 1`, `PublicRead = 2`;
- `StoragePermissionWrite`: `NoWrite = 0`, `OwnerWrite = 1`.

Each enum has `From<_> for i32`, so a write sets `permission_read: Some(StoragePermissionRead::PublicRead.into())`. A `None` lets the server apply its defaults (*confirm live*: owner read and owner write).

Reading a permission:
- `api::StorageObject` carries the permissions as plain `i32`.
- Hand-written `permission_read()` and `permission_write()` methods on it return `Option<StoragePermissionRead>` and `Option<StoragePermissionWrite>`, with `None` for an unknown value. This mirrors 4a's `state()` accessors.
- Short type names, and where they live, are the builder's choice (§7).

**Reads.** `read_storage_objects` sends `POST /v2/storage` with `{"object_ids": [...]}`. Every id names a `collection`, a `key` and a `user_id`.
- An id that names another user's object returns that object only if it is public.
- An object that does not exist, or that the caller may not read, is left out of the result. Pin which of the two happens (*confirm live*).

**Lists.** `list_storage_objects` lists a collection page by page.
- With `user_id`, it lists that user's objects. Without it, it lists public objects across users (*confirm live*).
- Pin the limit range and the default live.

**Deletes.** `delete_storage_objects` sends `PUT /v2/storage/delete`. An id with a `version` deletes only that version. Pin the mismatch answer live.

### 6.4 Leaderboards (`client/leaderboard.rs`)

Leaderboards are created server-side, never by the client.

**Writing a record.** `write_leaderboard_record` sends the score with `POST /v2/leaderboard/{leaderboardId}`.
- The record carries `score`, `subscore`, `metadata` (JSON text) and `operator`.
- `operator` takes the prost enum `api::Operator`, for example `api::Operator::Best.into()`. `NO_OVERRIDE` means "use the leaderboard's own operator".
- `score` and `subscore` are `int64`, so pbjson sends them as JSON strings. The server accepts that form (*confirm live*).
- These server answers must be pinned live:
  - a write to an unknown leaderboard;
  - a write to an authoritative leaderboard, which only the server may write;
  - each operator's effect on a second write.

**Listing records.** `list_leaderboard_records` filters by `owner_ids`, which come back in `owner_records` and not in `records` (*confirm live*). It pages with `cursor` and selects a past reset with `expiry`.

**Records around an owner.** `list_leaderboard_records_around_owner` returns the records around one owner. Pin live what an owner with no record gets.

**Deleting a record.** `delete_leaderboard_record` deletes the caller's own record. Pin live what an authoritative leaderboard answers.

### 6.5 Tournaments (`client/tournament.rs`)

Tournaments are created server-side. The existing `clientrpc.create_tournament` test RPC already makes them.

- **`list_tournaments`** filters by category range and by start and end time in Unix seconds (`UInt32Value`). Pin live:
  - which tournaments come back with no filters at all, since the server applies time defaults;
  - the limit range;
  - the cursor.
- **`join_tournament`** is needed before a write when the tournament has `join_required`. Pin both cases live: a write without a join and a second join.
- **`write_tournament_record`** follows `write_leaderboard_record`. A write outside the active window, or past `max_num_score`, gets a server error. Pin each one live.
- **`list_tournament_records`, `list_tournament_records_around_owner` and `delete_tournament_record`** follow their leaderboard twins.

### 6.6 Event, matchmaker stats and match listing (`client/misc.rs` or similar)

- **`event`** sends `POST /v2/event` and resolves to `()`.
  - 3.42 always marks a client event as external (`in.External = true`, `server/api_event.go:54`), so `external` in the request has no effect. The rustdoc says so.
  - Pin live what a `None` timestamp does.
- **`get_matchmaker_stats`** sends `GET /v2/matchmaker/stats`. Pin live what a server with no matchmaking history returns.
- **`list_matches`** sends `GET /v2/match`.
  - It lists relayed and authoritative matches.
  - `label` and `query` apply to authoritative matches only (*confirm live*).
  - Live tests make authoritative matches through the existing `clientrpc.create_authoritative_match`, and relayed matches through the socket.
  - Pin the limit range, the `min_size` and `max_size` filters, and the `authoritative` filter.

### 6.7 RPC (`client/rpc.rs`)

**The two methods.**
- `rpc(session, id, payload)` calls `POST /v2/rpc/{id}` with the bearer session. It goes through the bearer helpers, so it refreshes and retries once after a 401.
- `rpc_with_http_key(http_key, id, payload)` calls the same route with `Authorization: Basic base64("<key>:")` and no session. It does no refresh and no retry. A wrong key gets 401 `HTTP key invalid` (`server/api_rpc.go:38`), surfaced as `Error::Api`.

**The body.**
- **The payload is sent as a JSON string literal.** The 3.42 handler unmarshals the body into a Go `string` (`server/api_rpc.go:182-183`). A payload of `{"a":1}` therefore travels as `"{\"a\":1}"`, and a raw JSON object gets 400.
- **`None` sends no body.** The function then receives an empty payload (*confirm live*).
- The response is `{"payload": "<result>"}`, decoded into `api::Rpc`. An RPC function that returns an error surfaces as `Error::Api` with the status the function chose. The existing `clientrpc.rpc_error` pins this.

**`HttpKey`.** `HttpKey` is a public newtype over the key `String`.
- Its `Debug` prints `HttpKey(<redacted>)`, and it has no `Display`.
- A game builds it with `HttpKey::new(key)`, or with `From<String>` if the builder adds it.
- The type also makes an id and a key impossible to swap at a call site.
- The rustdoc of the type and of `rpc_with_http_key` says:
  - the key is a server secret;
  - this method is for dedicated servers and tools;
  - it must never ship in a game client.

**How the request layer sends the key** is the builder's choice (§7): a new `RouteAuth` variant, or a per-call override. The generated `RPC_FUNC` route stays `Bearer`.

**Closing the follow-up.** The `docs/follow-ups.md` item about `routes_gen.rs` mapping `RpcFunc` to Bearer is closed. The generated mapping is right for the session method, and the key method chooses its auth at call time. Record that in a comment in `xtask/src/routes_gen.rs` or in the request code.

### 6.8 Errors

There is no new error type. As in 4a, server rejections surface as `Error::Api` with the server's status, gRPC code and message. Each method's rustdoc names the answers a game would trip over, each one pinned live or cited from the 3.42 source.

### 6.9 Tests

- **Unit tests** for each method use `FakeHttpTransport` and assert:
  - the HTTP method and the encoded path;
  - the exact query keys, in order:
    - one key per element of a repeated field;
    - no key for `None`, an empty `String` or an empty `Vec`;
    - a key for `Some(0)` and `Some(false)`;
  - the JSON body, or no body;
  - the `Authorization` header: Bearer for session calls, Basic with the key for `rpc_with_http_key`.
- **HttpKey tests:**
  - `format!("{:?}", key)` and `format!("{:?}", request)` for an http-key RPC request never contain the key;
  - the request URL never contains it either.
- **The `list_groups` migration keeps every 4a test meaning.** The unit tests show that the struct form sends the same query as before for every filter combination that 4a tested.
- **Live tests run against the Docker Nakama 3.42 server,** one file per area: `tests/storage.rs`, `tests/leaderboards.rs`, `tests/tournaments.rs`, `tests/rpc.rs`, plus one file for event, stats and matches.
  - **Fresh accounts.** Every test uses fresh device accounts and unique names, as in 4a.
  - **Shared server state.** Leaderboards, tournaments and matches are server-global. Each test creates its own with a unique id and asserts membership by id, never a global count.
  - **Tournament categories.** Categories range from 0 to 127 *(confirm live)*, so tests that filter by category may still see other tests' tournaments. They assert that their own tournaments are present and that tournaments outside the filter are absent.
  - **`clientrpc.create_leaderboard`.** This new RPC in `tests/server/main.go` takes the leaderboard's settings in its JSON payload: `id`, `authoritative`, `sort_order`, `operator` and `reset_schedule`. It follows the shape of `clientrpc.create_tournament`.
  - **RPC tests use the server's default HTTP key, `defaulthttpkey`.** The test server sets none (*confirm live*). Cover:
    - an echo RPC through both methods;
    - a wrong key;
    - a `None` payload;
    - the error RPC.

### 6.10 Bevy

There is no per-endpoint code. Bevy games reach the 18 new methods, and the changed `list_groups`, through the existing generic bridge. `HttpKey` reaches Bevy users through the re-exported `nakama_client` types. Check that `bevy_nakama` and its examples and tests compile and pass.

### 6.11 Docs and tracking

- **`PARITY.md`:** the 18 rows become `done`. Only the 11 phase 4b rows stay `todo`.
- **`docs/follow-ups.md`:** close the two items in §2.2, and add any new deferred item.
- **README:** if its API overview lists endpoint areas, add the new ones.

## 7. Left to the builder

- **File layout and helper names:**
  - the shared code that builds a query from a request struct;
  - where the permission enums and their accessors live;
  - whether event, stats and matches share a file.

  Files must stay under the size rules.
- **How the request layer carries the HTTP key** (§6.7), as long as the key stays out of the URL and out of `Debug`.
- **Short public aliases** for nested types such as `LeaderboardRecordWrite`, if the long paths hurt the docs. Add them consistently or not at all.
- **Task order inside the plan.** Doing `list_groups` and the request-struct query builder first is suggested, because the other list methods reuse that builder.
- **Whether `HttpKey` also implements `From<String>`.**
