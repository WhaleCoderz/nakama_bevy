//! Groups against a live Nakama server; run with `cargo xtask itest`.
//!
//! S is the creator (superadmin) of each group; M, N and O are other fresh
//! device users.

mod common;

use common::{assert_api_error_message, client, device_session, unique};
use nakama_client::api::group_user_list::group_user::State;
use nakama_client::api::user_group_list::user_group;
use nakama_client::api::{
    CreateGroupRequest, Group, GroupList, GroupUserList, UpdateGroupRequest, UserGroupList,
};
use nakama_client::{Client, Error, GrpcCode, Session};
use std::fmt::Debug;

fn invalid<T: Debug>(result: Result<T, Error>, message: &str) {
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
}

fn not_found<T: Debug>(result: Result<T, Error>, message: &str) {
    assert_api_error_message(result, 404, GrpcCode::NotFound, message);
}

/// A well-formed id that belongs to no user and no group.
const UNKNOWN_ID: &str = "5b5cc2ae-8f0e-4f8c-9d6a-0d3c2f1e7a22";
const NIL_ID: &str = "00000000-0000-0000-0000-000000000000";
const LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";
const BAD_ID: &str = "Group ID must be a valid ID.";
const NO_UPDATE: &str = "Group not found or you're not allowed to update.";
const NO_DELETE: &str = "Group not found or you're not allowed to delete.";
const NO_PERMISSION: &str = "Group not found or permission denied.";

fn request(name: &str, open: bool, max_count: i32) -> CreateGroupRequest {
    CreateGroupRequest {
        name: name.to_owned(),
        open,
        max_count,
        lang_tag: "pt".to_owned(),
        ..Default::default()
    }
}

fn patch(group_id: &str) -> UpdateGroupRequest {
    UpdateGroupRequest {
        group_id: group_id.to_owned(),
        ..Default::default()
    }
}

fn rename(group_id: &str) -> UpdateGroupRequest {
    UpdateGroupRequest {
        group_id: group_id.to_owned(),
        description: Some("changed".to_owned()),
        ..Default::default()
    }
}

/// Creates a group as `owner` and returns its id.
async fn create(client: &Client, owner: &Session, name: &str, open: bool, max: i32) -> String {
    let group = client
        .create_group(owner, request(name, open, max))
        .await
        .unwrap();
    group.id
}

#[derive(Clone, Copy)]
enum Act {
    Add,
    Kick,
    Ban,
    Promote,
    Demote,
}

/// `caller` applies `act` to `target` in `group`.
async fn act(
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

async fn page(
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

async fn ugroups(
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
async fn lgroups(
    client: &Client,
    viewer: &Session,
    name: Option<&str>,
    lang: Option<&str>,
    members: Option<i32>,
    open: Option<bool>,
    limit: Option<i32>,
    cursor: Option<&str>,
) -> GroupList {
    let list = client.list_groups(viewer, name, lang, members, open, limit, cursor);
    list.await.unwrap()
}

/// The state of `user` in the group, or `None` when the list does not show them.
async fn state_of(client: &Client, viewer: &Session, group: &str, user: &Session) -> Option<State> {
    let list = page(client, viewer, group, Some(100), None, None).await;
    let found = list
        .group_users
        .iter()
        .find(|member| member.user.as_ref().unwrap().id == user.user_id());
    found.map(|member| member.state().expect("a known group state"))
}

/// Asserts the state of `user` in `group`, as `viewer` sees it.
async fn expect(c: &Client, viewer: &Session, group: &str, user: &Session, want: Option<State>) {
    assert_eq!(state_of(c, viewer, group, user).await, want);
}

/// The names of the groups `list_groups` returns for `name`, `lang_tag`,
/// `members` and `open`, sorted.
async fn names(
    client: &Client,
    session: &Session,
    (name, lang_tag): (Option<&str>, Option<&str>),
    (members, open): (Option<i32>, Option<bool>),
) -> Vec<String> {
    let list = lgroups(
        client,
        session,
        name,
        lang_tag,
        members,
        open,
        Some(100),
        None,
    );
    let list = list.await;
    let mut names: Vec<_> = list.groups.into_iter().map(|g| g.name).collect();
    names.sort();
    names
}

/// The group named `name`, as `list_groups` finds it by exact name.
async fn find(client: &Client, session: &Session, name: &str) -> Option<Group> {
    let list = lgroups(client, session, Some(name), None, None, None, None, None).await;
    list.groups.into_iter().next()
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn create_returns_the_group_and_creator_is_superadmin() {
    let client = client();
    let s = device_session(&client).await;
    let name = unique("grp");
    let group = client
        .create_group(
            &s,
            CreateGroupRequest {
                description: "A group".to_owned(),
                ..request(&name, true, 10)
            },
        )
        .await
        .unwrap();

    assert_eq!(group.name, name);
    assert_eq!(group.description, "A group");
    assert_eq!(group.lang_tag, "pt");
    assert_eq!(group.open, Some(true));
    assert_eq!(group.max_count, 10);
    assert_eq!(group.edge_count, 1);
    assert_eq!(group.creator_id, s.user_id());
    let members = page(&client, &s, &group.id, None, None, None).await;
    assert_eq!(members.group_users.len(), 1);
    let creator = &members.group_users[0];
    assert_eq!(creator.user.as_ref().unwrap().id, s.user_id());
    assert_eq!(creator.state(), Some(State::Superadmin));

    // A max_count of 0 means the server default of 100.
    let default = client
        .create_group(&s, request(&unique("grp"), true, 0))
        .await
        .unwrap();
    assert_eq!(default.max_count, 100);
    invalid(
        client
            .create_group(&s, request(&unique("grp"), true, -1))
            .await,
        "Group max count must be >= 1 when set.",
    );
    invalid(
        client.create_group(&s, request("", true, 10)).await,
        "Group name must be set.",
    );
    let taken = client.create_group(&s, request(&name, true, 10)).await;
    assert_api_error_message(taken, 409, GrpcCode::AlreadyExists, "Group name is in use.");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn non_ascii_name_round_trips_and_is_found() {
    let client = client();
    let s = device_session(&client).await;
    let name = format!("{} Clã dos Ventos", unique("grp"));
    let id = create(&client, &s, &name, true, 10).await;

    let found = find(&client, &s, &name).await.expect("the group is listed");

    assert_eq!(found.id, id);
    assert_eq!(found.name, name);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn update_one_field_keeps_the_rest() {
    let client = client();
    let s = device_session(&client).await;
    let name = unique("grp");
    let id = create(&client, &s, &name, true, 10).await;
    let edit = |change: fn(&mut UpdateGroupRequest)| {
        let request = UpdateGroupRequest {
            group_id: id.clone(),
            ..Default::default()
        };
        client.update_group(&s, {
            let mut r = request;
            change(&mut r);
            r
        })
    };

    edit(|u| u.description = Some("changed".to_owned()))
        .await
        .unwrap();
    let group = find(&client, &s, &name).await.unwrap();
    assert_eq!(group.name, name);
    assert_eq!(group.lang_tag, "pt");
    assert_eq!(group.description, "changed");
    assert_eq!(group.open, Some(true));

    edit(|u| u.open = Some(false)).await.unwrap();
    let group = find(&client, &s, &name).await.unwrap();
    assert_eq!(group.open, Some(false));
    assert_eq!(group.description, "changed");

    // An empty description is applied; an empty name or language is not.
    edit(|u| u.description = Some(String::new())).await.unwrap();
    assert_eq!(find(&client, &s, &name).await.unwrap().description, "");
    let message = "Group name cannot be empty.";
    invalid(edit(|u| u.name = Some(String::new())).await, message);
    let message = "Group language cannot be empty.";
    invalid(edit(|u| u.lang_tag = Some(String::new())).await, message);

    // Nothing to change, a taken name, and an unknown group.
    let message = "Specify at least one field to update.";
    invalid(edit(|_| ()).await, message);
    let other = unique("grp");
    create(&client, &device_session(&client).await, &other, true, 10).await;
    let taken = UpdateGroupRequest {
        name: Some(other),
        ..patch(&id)
    };
    invalid(
        client.update_group(&s, taken).await,
        "Group name is in use.",
    );
    for unknown in [UNKNOWN_ID, NIL_ID] {
        not_found(client.update_group(&s, rename(unknown)).await, NO_UPDATE);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_groups_filters() {
    let client = client();
    let s = device_session(&client).await;
    let m = device_session(&client).await;
    let prefix = unique("grp");
    let lang: String = unique("l").chars().rev().take(12).collect();
    let named = |suffix: &str| format!("{prefix} {suffix}");
    for (suffix, open) in [("a", true), ("b", false), ("c", true)] {
        let group = CreateGroupRequest {
            lang_tag: lang.clone(),
            ..request(&named(suffix), open, 10)
        };
        client.create_group(&s, group).await.unwrap();
    }
    // Group a gets a second member; b and c have one.
    let a_id = find(&client, &s, &named("a")).await.unwrap().id;
    client.join_group(&m, &a_id).await.unwrap();
    let all = vec![named("a"), named("b"), named("c")];

    // Filters other than the name combine; `members` is a maximum.
    let by = |open, members| names(&client, &s, (None, Some(&lang)), (members, open));
    assert_eq!(by(None, None).await, all);
    assert_eq!(by(Some(false), None).await, [named("b")]);
    assert_eq!(by(Some(true), None).await, [named("a"), named("c")]);
    assert_eq!(by(None, Some(1)).await, [named("b"), named("c")]);
    assert_eq!(by(None, Some(2)).await, all);
    assert_eq!(by(None, Some(0)).await, Vec::<String>::new());
    assert_eq!(by(Some(true), Some(1)).await, [named("c")]);
    let other = names(&client, &s, (None, Some("zz")), (None, None)).await;
    assert!(other.is_empty());

    // `name` matches case-insensitively, `%` and `_` are wildcards, and a
    // leading `%` or space is dropped.
    let by_name = |name: String| {
        let (client, s) = (&client, &s);
        async move { names(client, s, (Some(&name), None), (None, None)).await }
    };
    assert_eq!(by_name(format!("{prefix}%")).await, all);
    assert_eq!(by_name(named("a").to_uppercase()).await, [named("a")]);
    assert_eq!(by_name(format!("%{}", named("a"))).await, [named("a")]);
    assert_eq!(by_name(format!(" {}", named("a"))).await, [named("a")]);
    assert_eq!(by_name(named("_")).await, all);

    // `name` does not combine with any other filter.
    let message = "name filter cannot be combined with any other filter";
    let name = Some(format!("{prefix}%"));
    let with_lang = client.list_groups(&s, name.as_deref(), Some("pt"), None, None, None, None);
    invalid(with_lang.await, message);
    let with_open = client.list_groups(&s, name.as_deref(), None, None, Some(true), None, None);
    invalid(with_open.await, message);
    let with_members = client.list_groups(&s, name.as_deref(), None, Some(1), None, None, None);
    invalid(with_members.await, message);

    // The default page holds one group; the cursor leads to the next.
    let name = name.as_deref();
    let first = lgroups(&client, &s, name, None, None, None, None, None).await;
    assert_eq!(first.groups.len(), 1);
    assert_eq!(first.groups[0].name, named("a"));
    assert!(!first.cursor.is_empty());
    let cursor = Some(first.cursor.as_str());
    let second = lgroups(&client, &s, name, None, None, None, Some(1), cursor).await;
    assert_eq!(second.groups[0].name, named("b"));
    let page = lgroups(&client, &s, name, None, None, None, Some(100), None).await;
    assert_eq!(page.groups.len(), 3);
    assert_eq!(page.cursor, "");
    for limit in [0, 101, -1] {
        let result = client.list_groups(&s, name, None, None, None, Some(limit), None);
        invalid(result.await, LIMIT);
    }
    let result = client.list_groups(&s, None, None, None, None, None, Some("garbage"));
    assert_api_error_message(
        result.await,
        500,
        GrpcCode::Internal,
        "Error while trying to list groups.",
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn open_group_join_and_leave() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let name = unique("grp");
    let id = create(&client, &s, &name, true, 10).await;

    client.join_group(&m, &id).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Member)).await;
    let groups = ugroups(&client, &m, &m.user_id(), None, None, None).await;
    assert_eq!(groups.user_groups.len(), 1);
    assert_eq!(groups.user_groups[0].group.as_ref().unwrap().name, name);
    assert_eq!(
        groups.user_groups[0].state(),
        Some(user_group::State::Member)
    );
    assert_eq!(find(&client, &s, &name).await.unwrap().edge_count, 2);

    // Joining again, or joining a group one created, changes nothing.
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&s, &id).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
    assert_eq!(find(&client, &s, &name).await.unwrap().edge_count, 2);

    client.leave_group(&m, &id).await.unwrap();
    expect(&client, &s, &id, &m, None).await;
    let groups = ugroups(&client, &m, &m.user_id(), None, None, None).await;
    assert!(groups.user_groups.is_empty());
    // Leaving a group one is not in is accepted.
    client.leave_group(&m, &id).await.unwrap();

    // The last superadmin cannot leave while others remain; the last member can.
    client.join_group(&m, &id).await.unwrap();
    invalid(
        client.leave_group(&s, &id).await,
        "Cannot leave group when you are the last superadmin.",
    );
    client.leave_group(&m, &id).await.unwrap();
    client.leave_group(&s, &id).await.unwrap();
    assert!(find(&client, &s, &name).await.is_none());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn closed_group_join_is_a_request_accepted_by_add() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, o) = (device_session(&client).await, device_session(&client).await);
    let name = unique("grp");
    let id = create(&client, &s, &name, false, 10).await;

    client.join_group(&m, &id).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::JoinRequest)).await;
    let groups = ugroups(&client, &m, &m.user_id(), None, None, None).await;
    let request = Some(user_group::State::JoinRequest);
    assert_eq!(groups.user_groups[0].state(), request);
    client.join_group(&m, &id).await.unwrap();
    assert_eq!(find(&client, &s, &name).await.unwrap().edge_count, 1);

    act(&client, &s, &id, Act::Add, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Member)).await;
    assert_eq!(find(&client, &s, &name).await.unwrap().edge_count, 2);

    // A request is rejected by kick, and withdrawn by leave.
    client.join_group(&n, &id).await.unwrap();
    act(&client, &s, &id, Act::Kick, &n).await.unwrap();
    expect(&client, &s, &id, &n, None).await;
    client.join_group(&n, &id).await.unwrap();
    client.leave_group(&n, &id).await.unwrap();
    expect(&client, &s, &id, &n, None).await;

    // Promote and demote leave a request as it is; add works without one.
    client.join_group(&n, &id).await.unwrap();
    act(&client, &s, &id, Act::Promote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::JoinRequest)).await;
    act(&client, &s, &id, Act::Add, &o).await.unwrap();
    expect(&client, &s, &id, &o, Some(State::Member)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn promote_and_demote_move_one_step() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let n = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Admin)).await;
    // The server lets a superadmin promote an admin to superadmin.
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Superadmin)).await;
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Superadmin)).await;

    act(&client, &s, &id, Act::Demote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Admin)).await;
    act(&client, &s, &id, Act::Demote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Member)).await;
    act(&client, &s, &id, Act::Demote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Member)).await;

    // An admin promotes a member to admin, but not an admin further, and
    // demotes another admin to member. Neither touches a superadmin.
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    act(&client, &m, &id, Act::Promote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Admin)).await;
    act(&client, &m, &id, Act::Promote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Admin)).await;
    act(&client, &m, &id, Act::Demote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Member)).await;
    act(&client, &m, &id, Act::Demote, &s).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
    // A user's own role is never changed by the user.
    act(&client, &m, &id, Act::Promote, &m).await.unwrap();
    act(&client, &s, &id, Act::Demote, &s).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Admin)).await;
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn kick_and_ban() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, o) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    // A kicked user may join again.
    act(&client, &s, &id, Act::Kick, &n).await.unwrap();
    expect(&client, &s, &id, &n, None).await;
    client.join_group(&n, &id).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Member)).await;

    // A banned user is removed, and joining or adding them changes nothing.
    act(&client, &s, &id, Act::Ban, &m).await.unwrap();
    expect(&client, &s, &id, &m, None).await;
    client.join_group(&m, &id).await.unwrap();
    expect(&client, &s, &id, &m, None).await;
    act(&client, &s, &id, Act::Add, &m).await.unwrap();
    expect(&client, &s, &id, &m, None).await;
    let groups = ugroups(&client, &m, &m.user_id(), None, None, None).await;
    assert!(groups.user_groups.is_empty());
    // Kicking a banned user lifts the ban.
    act(&client, &s, &id, Act::Kick, &m).await.unwrap();
    client.join_group(&m, &id).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Member)).await;

    // Banning someone who is not in the group does nothing.
    act(&client, &s, &id, Act::Ban, &o).await.unwrap();
    client.join_group(&o, &id).await.unwrap();
    expect(&client, &s, &id, &o, Some(State::Member)).await;
    // A user cannot kick or ban themselves.
    act(&client, &s, &id, Act::Kick, &s).await.unwrap();
    act(&client, &s, &id, Act::Ban, &s).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn permissions_are_enforced() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, x) = (device_session(&client).await, device_session(&client).await);
    let o = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    // A member and an outsider are refused alike.
    for user in [&m, &x] {
        not_found(client.update_group(user, rename(&id)).await, NO_UPDATE);
        not_found(act(&client, user, &id, Act::Kick, &n).await, NO_PERMISSION);
        invalid(client.delete_group(user, &id).await, NO_DELETE);
        not_found(act(&client, user, &id, Act::Add, &n).await, NO_PERMISSION);
        not_found(act(&client, user, &id, Act::Ban, &n).await, NO_PERMISSION);
        not_found(
            act(&client, user, &id, Act::Promote, &n).await,
            NO_PERMISSION,
        );
        not_found(
            act(&client, user, &id, Act::Demote, &n).await,
            NO_PERMISSION,
        );
    }
    // An unknown group answers the same as a refusal.
    not_found(
        act(&client, &s, UNKNOWN_ID, Act::Kick, &n).await,
        NO_PERMISSION,
    );
    invalid(client.delete_group(&s, UNKNOWN_ID).await, NO_DELETE);

    // An admin updates, adds, kicks and bans members, but cannot delete,
    // and a kick or ban of a superadmin is accepted and does nothing.
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    client.update_group(&m, rename(&id)).await.unwrap();
    invalid(client.delete_group(&m, &id).await, NO_DELETE);
    act(&client, &m, &id, Act::Kick, &s).await.unwrap();
    act(&client, &m, &id, Act::Ban, &s).await.unwrap();
    expect(&client, &m, &id, &s, Some(State::Superadmin)).await;
    act(&client, &m, &id, Act::Kick, &n).await.unwrap();
    expect(&client, &m, &id, &n, None).await;
    client.join_group(&n, &id).await.unwrap();
    act(&client, &m, &id, Act::Ban, &n).await.unwrap();
    expect(&client, &m, &id, &n, None).await;
    // An admin cannot kick or ban another admin.
    client.join_group(&o, &id).await.unwrap();
    act(&client, &s, &id, Act::Promote, &o).await.unwrap();
    act(&client, &m, &id, Act::Ban, &o).await.unwrap();
    act(&client, &m, &id, Act::Kick, &o).await.unwrap();
    expect(&client, &m, &id, &o, Some(State::Admin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn full_group_rejects_join() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let n = device_session(&client).await;
    let full = "Group is full.";

    // The creator counts as the one member.
    let id = create(&client, &s, &unique("grp"), true, 1).await;
    invalid(client.join_group(&m, &id).await, full);

    // Requests to a closed group are taken until the members fill it; adding
    // past the maximum is refused.
    let id = create(&client, &s, &unique("grp"), false, 2).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();
    act(&client, &s, &id, Act::Add, &m).await.unwrap();
    invalid(act(&client, &s, &id, Act::Add, &n).await, full);
    expect(&client, &s, &id, &n, Some(State::JoinRequest)).await;
    invalid(
        client.join_group(&device_session(&client).await, &id).await,
        full,
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_group_removes_it() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let name = unique("grp");
    let id = create(&client, &s, &name, true, 10).await;
    client.join_group(&m, &id).await.unwrap();

    client.delete_group(&s, &id).await.unwrap();

    assert!(find(&client, &s, &name).await.is_none());
    not_found(client.join_group(&m, &id).await, "Group not found.");
    invalid(client.delete_group(&s, &id).await, NO_DELETE);
    not_found(client.update_group(&s, rename(&id)).await, NO_UPDATE);
    not_found(act(&client, &s, &id, Act::Kick, &m).await, NO_PERMISSION);
    let members = page(&client, &s, &id, None, None, None).await;
    assert!(members.group_users.is_empty());
    let groups = ugroups(&client, &m, &m.user_id(), None, None, None).await;
    assert!(groups.user_groups.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn empty_user_ids_is_pinned() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;

    // An empty list is accepted and does nothing, even from an outsider or
    // for an unknown group, except demote, which refuses it.
    for group in [id.as_str(), UNKNOWN_ID] {
        for user in [&s, &m] {
            client.add_group_users(user, group, &[]).await.unwrap();
            client.kick_group_users(user, group, &[]).await.unwrap();
            client.ban_group_users(user, group, &[]).await.unwrap();
            client.promote_group_users(user, group, &[]).await.unwrap();
            invalid(
                client.demote_group_users(user, group, &[]).await,
                "User IDs must be set.",
            );
        }
    }

    // A well-formed id of no user is refused by add and ignored by the rest.
    invalid(
        client.add_group_users(&s, &id, &[UNKNOWN_ID]).await,
        "One or more users not found.",
    );
    client
        .kick_group_users(&s, &id, &[UNKNOWN_ID])
        .await
        .unwrap();
    client
        .ban_group_users(&s, &id, &[UNKNOWN_ID])
        .await
        .unwrap();
    client
        .promote_group_users(&s, &id, &[UNKNOWN_ID])
        .await
        .unwrap();
    client
        .demote_group_users(&s, &id, &[UNKNOWN_ID])
        .await
        .unwrap();
    // The nil id and a malformed id are refused by every one of them.
    let message = "User ID must be a valid ID.";
    for bad in [NIL_ID, "not-a-uuid"] {
        invalid(client.add_group_users(&s, &id, &[bad]).await, message);
        invalid(client.kick_group_users(&s, &id, &[bad]).await, message);
    }
    // Adding oneself is accepted and does nothing.
    act(&client, &s, &id, Act::Add, &s).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn malformed_group_id_is_an_api_error() {
    let client = client();
    let s = device_session(&client).await;
    let bad = "not-a-uuid";

    invalid(client.join_group(&s, bad).await, BAD_ID);
    invalid(client.leave_group(&s, bad).await, BAD_ID);
    invalid(client.delete_group(&s, bad).await, BAD_ID);
    invalid(client.update_group(&s, rename(bad)).await, BAD_ID);
    invalid(client.add_group_users(&s, bad, &[]).await, BAD_ID);
    invalid(client.kick_group_users(&s, bad, &[]).await, BAD_ID);
    invalid(
        client.list_group_users(&s, bad, None, None, None).await,
        BAD_ID,
    );
    // The message of a malformed user id also says "Group ID".
    invalid(
        client.list_user_groups(&s, bad, None, None, None).await,
        BAD_ID,
    );

    // An empty id: update and delete are refused by the server; the others
    // reach no route at all.
    let unset = "Group ID must be set.";
    invalid(client.update_group(&s, rename("")).await, unset);
    invalid(client.delete_group(&s, "").await, unset);
    let join = client.join_group(&s, "").await;
    assert_api_error_message(join, 501, GrpcCode::Unimplemented, "Method Not Allowed");
    let add = client.add_group_users(&s, "", &[&s.user_id()]).await;
    assert_api_error_message(add, 501, GrpcCode::Unimplemented, "Method Not Allowed");

    // A well-formed id of no group, and the nil id.
    for unknown in [UNKNOWN_ID, NIL_ID] {
        not_found(client.join_group(&s, unknown).await, "Group not found.");
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn member_lists_page_and_filter() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let n = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    let all = page(&client, &s, &id, None, None, None).await;
    // Any user may list the members, a member or not.
    let outsider = device_session(&client).await;
    let seen = page(&client, &outsider, &id, None, None, None).await;
    assert_eq!(seen.group_users.len(), 3);
    assert_eq!(all.group_users.len(), 3);
    assert_eq!(all.cursor, "");
    let first = page(&client, &s, &id, Some(1), None, None).await;
    assert_eq!(first.group_users.len(), 1);
    assert!(!first.cursor.is_empty());
    let next = page(&client, &s, &id, Some(100), None, Some(&first.cursor)).await;
    assert_eq!(next.group_users.len(), 2);
    for (state, count) in [
        (State::Superadmin, 1),
        (State::Member, 2),
        (State::Admin, 0),
    ] {
        let list = page(&client, &s, &id, None, Some(state), None).await;
        assert_eq!(list.group_users.len(), count, "{state:?}");
    }
    let unknown = page(&client, &s, UNKNOWN_ID, None, None, None).await;
    assert!(unknown.group_users.is_empty());

    // list_user_groups shows any user's groups, and filters by role.
    let mine = |state| client.list_user_groups(&s, &m.user_id(), None, state, None);
    assert_eq!(mine(None).await.unwrap().user_groups.len(), 1);
    let member = Some(user_group::State::Member);
    assert_eq!(mine(member).await.unwrap().user_groups.len(), 1);
    let admin = Some(user_group::State::Admin);
    assert_eq!(mine(admin).await.unwrap().user_groups.len(), 0);
    let nobody = ugroups(&client, &s, UNKNOWN_ID, None, None, None).await;
    assert!(nobody.user_groups.is_empty());

    // Both lists take a limit of 1 to 100 and refuse a made-up cursor.
    for limit in [0, 101, -1] {
        let members = client.list_group_users(&s, &id, Some(limit), None, None);
        invalid(members.await, LIMIT);
        let groups = client.list_user_groups(&s, &s.user_id(), Some(limit), None, None);
        invalid(groups.await, LIMIT);
    }
    let members = client.list_group_users(&s, &id, None, None, Some("junk"));
    invalid(members.await, "Cursor is invalid.");
    let groups = client.list_user_groups(&s, &s.user_id(), None, None, Some("junk"));
    invalid(groups.await, "Cursor is invalid.");
}
