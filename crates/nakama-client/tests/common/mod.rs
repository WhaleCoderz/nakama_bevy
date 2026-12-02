//! Helpers for the integration tests that talk to a live Nakama server.

#![allow(dead_code)] // each test binary uses a different subset

use nakama_client::api::group_user_list::group_user::State;
use nakama_client::api::user_group_list::user_group;
use nakama_client::api::{
    CreateGroupRequest, Group, GroupList, GroupUserList, ListGroupsRequest, UpdateGroupRequest,
    UserGroupList,
};
use nakama_client::realtime::UserPresence;
use nakama_client::{
    AuthOptions, Client, ClientConfig, Error, GrpcCode, Protocol, RealtimeEvent, Session, Socket,
    SocketConfig,
};
use std::fmt::Debug;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast::{self, error::TryRecvError};

/// The host and port of the test server: `NAKAMA_HOST` (default `127.0.0.1`)
/// and `NAKAMA_PORT` (default `7350`).
fn server_addr() -> (String, u16) {
    let host = std::env::var("NAKAMA_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = std::env::var("NAKAMA_PORT").map_or(7350, |port| {
        port.parse().expect("NAKAMA_PORT must be a port number")
    });
    (host, port)
}

/// The base URL of the test server, for the tests that send a raw request.
pub fn server_url() -> String {
    let (host, port) = server_addr();
    format!("http://{host}:{port}")
}

/// A client for the test server using the `defaultkey` server key.
pub fn client() -> Client {
    let (host, port) = server_addr();
    let config = ClientConfig {
        server_key: "defaultkey".to_owned(),
        host,
        port,
        ..ClientConfig::default()
    };
    Client::new(config).expect("failed to build client")
}

/// A value unique to this call, at least 10 characters long, so it is valid
/// as a device id (10–128 chars) and a custom id (6–128 chars).
pub fn unique(prefix: &str) -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before 1970")
        .as_nanos();
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{nanos}-{count}")
}

/// A session for a freshly created device account.
pub async fn device_session(client: &Client) -> Session {
    client
        .authenticate_device(&unique("device"), AuthOptions::default())
        .await
        .expect("device authentication failed")
}

/// Asserts an `Error::Api` with exactly this HTTP `status` and gRPC `code`,
/// as the live server answers. A broken header or body gets another answer.
pub fn assert_api_error<T: Debug>(result: Result<T, Error>, status: u16, code: GrpcCode) {
    match result {
        Err(Error::Api {
            status: got_status,
            code: got_code,
            ..
        }) if got_status == status && got_code == code => {}
        other => panic!("expected Error::Api {{ {status}, {code:?} }}, got {other:?}"),
    }
}

/// Like [`assert_api_error`], and also pins the message. Use it where the
/// status and code alone are ambiguous: Nakama answers a rejected credential,
/// a rejected session and a wrong server key all with 401 Unauthenticated.
pub fn assert_api_error_message<T: Debug>(
    result: Result<T, Error>,
    status: u16,
    code: GrpcCode,
    message: &str,
) {
    match result {
        Err(Error::Api {
            status: got_status,
            code: got_code,
            message: got_message,
        }) if got_status == status && got_code == code && got_message == message => {}
        other => panic!("expected Error::Api {{ {status}, {code:?}, {message:?} }}, got {other:?}"),
    }
}

/// Asserts a third-party credential rejected with 401 Unauthenticated and
/// `message`, without a session refresh: the client never resends a
/// credential call after a 401.
pub fn assert_credential_rejected(
    result: Result<(), Error>,
    message: &str,
    refreshed: &mut broadcast::Receiver<Session>,
) {
    assert_api_error_message(result, 401, GrpcCode::Unauthenticated, message);
    let refresh = refreshed.try_recv().map(|_| ());
    assert_eq!(
        refresh,
        Err(TryRecvError::Empty),
        "the session was refreshed"
    );
}

/// A device session and a socket connected with it over `protocol`.
pub async fn connected_socket(protocol: Protocol) -> (Client, Session, Socket) {
    let client = client();
    let session = device_session(&client).await;
    let socket = client.create_socket(SocketConfig {
        protocol,
        ..SocketConfig::default()
    });
    socket
        .connect(&session, false)
        .await
        .expect("socket connect failed");
    (client, session, socket)
}

/// The first event `pick` maps to `Some`, within 30 seconds (the matchmaker
/// runs every 15 seconds by default); other events are
/// skipped.
pub async fn next_event<T>(
    events: &mut broadcast::Receiver<RealtimeEvent>,
    mut pick: impl FnMut(RealtimeEvent) -> Option<T>,
) -> T {
    let wait = async {
        loop {
            let event = events.recv().await.expect("event channel closed");
            if let Some(found) = pick(event) {
                return found;
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(30), wait)
        .await
        .expect("timed out waiting for a realtime event")
}

/// Waits `within` and panics if `pick` maps an event to `Some` before then;
/// other events are skipped.
pub async fn no_event<T>(
    events: &mut broadcast::Receiver<RealtimeEvent>,
    within: Duration,
    mut pick: impl FnMut(RealtimeEvent) -> Option<T>,
) {
    let wait = async {
        loop {
            let event = events.recv().await.expect("event channel closed");
            if pick(event).is_some() {
                return;
            }
        }
    };
    if tokio::time::timeout(within, wait).await.is_ok() {
        panic!("an unexpected realtime event arrived within {within:?}");
    }
}

/// How long a test waits to be sure an event does not arrive.
pub const QUIET: Duration = Duration::from_secs(2);

/// A user with a connected socket, subscribed to its events from the start.
pub struct Member {
    pub client: Client,
    pub session: Session,
    pub socket: Socket,
    pub events: broadcast::Receiver<RealtimeEvent>,
}

pub async fn member(protocol: Protocol) -> Member {
    let (client, session, socket) = connected_socket(protocol).await;
    let events = socket.events();
    Member {
        client,
        session,
        socket,
        events,
    }
}

/// The user ids in `presences`, in order.
pub fn user_ids(presences: &[UserPresence]) -> Vec<&str> {
    presences.iter().map(|p| p.user_id.as_str()).collect()
}

// Group helpers shared by `tests/groups.rs` and `tests/group_members.rs`.

/// A well-formed id that belongs to no user and no group.
pub const UNKNOWN_ID: &str = "5b5cc2ae-8f0e-4f8c-9d6a-0d3c2f1e7a22";
pub const NIL_ID: &str = "00000000-0000-0000-0000-000000000000";
pub const LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";
pub const NO_UPDATE: &str = "Group not found or you're not allowed to update.";
pub const NO_DELETE: &str = "Group not found or you're not allowed to delete.";
pub const NO_PERMISSION: &str = "Group not found or permission denied.";

/// Asserts a 400 InvalidArgument with `message`.
pub fn invalid<T: Debug>(result: Result<T, Error>, message: &str) {
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
}

/// Asserts a 404 NotFound with `message`.
pub fn not_found<T: Debug>(result: Result<T, Error>, message: &str) {
    assert_api_error_message(result, 404, GrpcCode::NotFound, message);
}

pub fn request(name: &str, open: bool, max_count: i32) -> CreateGroupRequest {
    CreateGroupRequest {
        name: name.to_owned(),
        open,
        max_count,
        lang_tag: "pt".to_owned(),
        ..Default::default()
    }
}

/// An update of `group_id` that sets only the description.
pub fn rename(group_id: &str) -> UpdateGroupRequest {
    UpdateGroupRequest {
        group_id: group_id.to_owned(),
        description: Some("changed".to_owned()),
        ..Default::default()
    }
}

/// Creates a group as `owner` and returns its id.
pub async fn create(client: &Client, owner: &Session, name: &str, open: bool, max: i32) -> String {
    let group = client.create_group(owner, request(name, open, max)).await;
    group.unwrap().id
}

#[derive(Clone, Copy)]
pub enum Act {
    Add,
    Kick,
    Ban,
    Promote,
    Demote,
}

/// `caller` applies `act` to `target` in `group`.
pub async fn act(
    client: &Client,
    caller: &Session,
    group: &str,
    act: Act,
    target: &Session,
) -> Result<(), Error> {
    let id = target.user_id();
    let ids = [id.as_str()];
    match act {
        Act::Add => client.add_group_users(caller, group, &ids).await,
        Act::Kick => client.kick_group_users(caller, group, &ids).await,
        Act::Ban => client.ban_group_users(caller, group, &ids).await,
        Act::Promote => client.promote_group_users(caller, group, &ids).await,
        Act::Demote => client.demote_group_users(caller, group, &ids).await,
    }
}

pub async fn page(
    client: &Client,
    viewer: &Session,
    group: &str,
    limit: Option<i32>,
    state: Option<State>,
    cursor: Option<&str>,
) -> GroupUserList {
    let list = client.list_group_users(viewer, group, limit, state, cursor);
    list.await.unwrap()
}

pub async fn ugroups(
    client: &Client,
    viewer: &Session,
    user: &str,
    limit: Option<i32>,
    state: Option<user_group::State>,
    cursor: Option<&str>,
) -> UserGroupList {
    let list = client.list_user_groups(viewer, user, limit, state, cursor);
    list.await.unwrap()
}

#[allow(clippy::too_many_arguments)]
pub async fn lgroups(
    client: &Client,
    viewer: &Session,
    name: Option<&str>,
    lang: Option<&str>,
    members: Option<i32>,
    open: Option<bool>,
    limit: Option<i32>,
    cursor: Option<&str>,
) -> GroupList {
    let request = ListGroupsRequest {
        name: name.unwrap_or_default().to_owned(),
        lang_tag: lang.unwrap_or_default().to_owned(),
        members,
        open,
        limit,
        cursor: cursor.unwrap_or_default().to_owned(),
    };
    client.list_groups(viewer, request).await.unwrap()
}

/// The group named `name`, as `list_groups` finds it by exact name.
pub async fn find(client: &Client, session: &Session, name: &str) -> Option<Group> {
    let list = lgroups(client, session, Some(name), None, None, None, None, None).await;
    list.groups.into_iter().next()
}

/// Asserts the state of `user` in `group` as `viewer` sees it, `None` when
/// the member list does not show them.
pub async fn expect(
    c: &Client,
    viewer: &Session,
    group: &str,
    user: &Session,
    want: Option<State>,
) {
    let list = page(c, viewer, group, Some(100), None, None).await;
    let found = list
        .group_users
        .iter()
        .find(|member| member.user.as_ref().unwrap().id == user.user_id());
    let state = found.map(|member| member.state().expect("a known group state"));
    assert_eq!(state, want);
}

/// Creates a leaderboard through the test server's `clientrpc.create_leaderboard`
/// and returns its id. `settings` is the RPC payload: `id` is required;
/// `authoritative`, `sort_order`, `operator` and `reset_schedule` are optional.
pub async fn create_leaderboard(
    client: &Client,
    session: &Session,
    settings: serde_json::Value,
) -> String {
    let payload = settings.to_string();
    let reply = client
        .rpc(session, "clientrpc.create_leaderboard", Some(&payload))
        .await
        .expect("create_leaderboard rpc failed");
    let reply: serde_json::Value = serde_json::from_str(&reply.payload).unwrap();
    reply["leaderboard_id"].as_str().unwrap().to_owned()
}

/// Creates a tournament through the `clientrpc.create_tournament` test RPC and
/// returns its id. `settings` is the RPC payload; every key is optional. The
/// defaults are `authoritative: true`, `join_required: true`, `max_num_score:
/// 3` and `category: 1`; it starts now, has no end (`end_time` 0), and each window lasts
/// `duration` 3600 seconds.
pub async fn create_tournament(
    client: &Client,
    session: &Session,
    settings: serde_json::Value,
) -> String {
    let payload = settings.to_string();
    let reply = client
        .rpc(session, "clientrpc.create_tournament", Some(&payload))
        .await
        .expect("create_tournament rpc failed");
    let reply: serde_json::Value = serde_json::from_str(&reply.payload).unwrap();
    reply["tournament_id"].as_str().unwrap().to_owned()
}

/// Creates a tournament that accepts client writes (`authoritative` is forced
/// to `false`) and joins it as `session`.
pub async fn joined_tournament(
    client: &Client,
    session: &Session,
    settings: serde_json::Value,
) -> String {
    let mut settings = settings;
    settings["authoritative"] = false.into();
    let id = create_tournament(client, session, settings).await;
    client.join_tournament(session, &id).await.unwrap();
    id
}

/// A `Struct` from a JSON object, for the generic purchase and subscription
/// payloads. Panics on anything but an object.
pub fn fake_payload(pairs: serde_json::Value) -> pbjson_types::Struct {
    serde_json::from_value(pairs).expect("a JSON object")
}
