//! Group membership, roles, kick and ban against a live Nakama server; run
//! with `cargo xtask itest`. Lifecycle and lists are in `groups.rs`.
//!
//! S is the creator (superadmin) of each group; M, N and O are other fresh
//! device users, and X is never a member.

mod common;

use common::{
    Act, NIL_ID, NO_DELETE, NO_PERMISSION, NO_UPDATE, UNKNOWN_ID, act, client, create,
    device_session, expect, find, invalid, not_found, page, rename, ugroups, unique,
};
use nakama_client::api::GroupMemberState as State;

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
    let request = Some(State::JoinRequest);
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

    // Promote leaves a request as it is; add works without one.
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
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();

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
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn admin_promotes_and_demotes_only_below_superadmin() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let n = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();

    // An admin promotes a member to admin, but not an admin further, and
    // demotes another admin to member. It does not touch a superadmin.
    act(&client, &m, &id, Act::Promote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Admin)).await;
    act(&client, &m, &id, Act::Promote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Admin)).await;
    act(&client, &m, &id, Act::Demote, &n).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::Member)).await;
    act(&client, &m, &id, Act::Demote, &s).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
    // An admin's own role is not changed by the admin.
    act(&client, &m, &id, Act::Promote, &m).await.unwrap();
    act(&client, &m, &id, Act::Demote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Admin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn superadmin_does_not_change_own_role_with_another_superadmin() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    for _ in 0..2 {
        act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    }
    expect(&client, &s, &id, &m, Some(State::Superadmin)).await;

    // With a second superadmin present, the last-superadmin rule cannot be
    // what keeps a superadmin from demoting themselves.
    act(&client, &s, &id, Act::Demote, &s).await.unwrap();
    act(&client, &m, &id, Act::Demote, &m).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
    expect(&client, &s, &id, &m, Some(State::Superadmin)).await;
    act(&client, &s, &id, Act::Promote, &s).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;

    // A user cannot kick or ban themselves. With a second superadmin, the
    // last-superadmin rule cannot be what refuses it.
    act(&client, &s, &id, Act::Kick, &s).await.unwrap();
    act(&client, &s, &id, Act::Ban, &s).await.unwrap();
    act(&client, &m, &id, Act::Kick, &m).await.unwrap();
    act(&client, &m, &id, Act::Ban, &m).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
    expect(&client, &s, &id, &m, Some(State::Superadmin)).await;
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
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn superadmin_kicks_and_bans_admins_and_superadmins() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, o) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    for user in [&m, &n, &o] {
        client.join_group(user, &id).await.unwrap();
    }
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    for _ in 0..2 {
        act(&client, &s, &id, Act::Promote, &n).await.unwrap();
    }
    act(&client, &s, &id, Act::Promote, &o).await.unwrap();

    // Kick an admin and a superadmin, then ban an admin.
    act(&client, &s, &id, Act::Kick, &m).await.unwrap();
    expect(&client, &s, &id, &m, None).await;
    act(&client, &s, &id, Act::Kick, &n).await.unwrap();
    expect(&client, &s, &id, &n, None).await;
    act(&client, &s, &id, Act::Ban, &o).await.unwrap();
    expect(&client, &s, &id, &o, None).await;
    // Ban a superadmin, with the creator still there.
    client.join_group(&n, &id).await.unwrap();
    for _ in 0..2 {
        act(&client, &s, &id, Act::Promote, &n).await.unwrap();
    }
    act(&client, &s, &id, Act::Ban, &n).await.unwrap();
    expect(&client, &s, &id, &n, None).await;
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn banned_users_are_listed_only_with_the_banned_filter() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let n = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();
    act(&client, &s, &id, Act::Ban, &m).await.unwrap();
    act(&client, &s, &id, Act::Ban, &n).await.unwrap();

    let banned = Some(State::Banned);
    let first = page(&client, &s, &id, Some(1), banned, None).await;
    assert_eq!(first.group_users.len(), 1);
    assert!(!first.cursor.is_empty());
    assert_eq!(first.group_users[0].state(), banned);
    let next = page(&client, &s, &id, Some(1), banned, Some(&first.cursor)).await;
    assert_eq!(next.group_users.len(), 1);
    assert_eq!(next.group_users[0].state(), banned);
    let mut listed: Vec<String> = [&first, &next]
        .iter()
        .map(|p| p.group_users[0].user.as_ref().unwrap().id.clone())
        .collect();
    let mut want = vec![m.user_id(), n.user_id()];
    listed.sort();
    want.sort();
    assert_eq!(listed, want);

    expect(&client, &s, &id, &m, None).await;
    // Nakama 3.42 stores a ban only on the group's side.
    let uid = m.user_id();
    assert!(
        ugroups(&client, &m, &uid, None, banned, None)
            .await
            .user_groups
            .is_empty()
    );
    assert!(
        ugroups(&client, &m, &uid, None, None, None)
            .await
            .user_groups
            .is_empty()
    );

    // Kicking lifts the ban.
    act(&client, &s, &id, Act::Kick, &m).await.unwrap();
    let left = page(&client, &s, &id, Some(100), banned, None).await;
    assert_eq!(left.group_users.len(), 1);
    assert_eq!(left.group_users[0].user.as_ref().unwrap().id, n.user_id());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn ban_group_users_bans_every_user_of_one_call() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let n = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    let (mid, nid) = (m.user_id(), n.user_id());
    client
        .ban_group_users(&s, &id, &[mid.as_str(), nid.as_str()])
        .await
        .unwrap();

    let banned = Some(State::Banned);
    let sorted_ids = |list: nakama_client::api::GroupUserList| {
        let mut ids: Vec<String> = list
            .group_users
            .iter()
            .map(|u| u.user.as_ref().unwrap().id.clone())
            .collect();
        ids.sort();
        ids
    };
    let mut want = vec![mid.clone(), nid.clone()];
    want.sort();
    let listed = page(&client, &s, &id, Some(100), banned, None).await;
    assert!(listed.group_users.iter().all(|u| u.state() == banned));
    assert_eq!(sorted_ids(listed), want);

    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    let default = page(&client, &s, &id, Some(100), None, None).await;
    let default_ids = sorted_ids(default);
    assert!(!default_ids.contains(&mid) && !default_ids.contains(&nid));
    let still = page(&client, &s, &id, Some(100), banned, None).await;
    assert_eq!(sorted_ids(still), want);

    // The same list again is accepted and changes nothing.
    client
        .ban_group_users(&s, &id, &[mid.as_str(), nid.as_str()])
        .await
        .unwrap();
    let again = page(&client, &s, &id, Some(100), banned, None).await;
    assert_eq!(sorted_ids(again), want);
    let default = page(&client, &s, &id, Some(100), None, None).await;
    let default_ids = sorted_ids(default);
    assert!(!default_ids.contains(&mid) && !default_ids.contains(&nid));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn members_and_outsiders_are_refused() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, x) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client.join_group(&n, &id).await.unwrap();

    for user in [&m, &x] {
        not_found(client.update_group(user, rename(&id)).await, NO_UPDATE);
        invalid(client.delete_group(user, &id).await, NO_DELETE);
        for what in [Act::Add, Act::Kick, Act::Ban, Act::Promote, Act::Demote] {
            not_found(act(&client, user, &id, what, &n).await, NO_PERMISSION);
        }
    }
    // An unknown group answers the same as a refusal, for add too.
    let kick = act(&client, &s, UNKNOWN_ID, Act::Kick, &n).await;
    not_found(kick, NO_PERMISSION);
    let add = act(&client, &x, UNKNOWN_ID, Act::Add, &n).await;
    not_found(add, NO_PERMISSION);
    invalid(client.delete_group(&s, UNKNOWN_ID).await, NO_DELETE);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn admin_powers_and_limits() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, o) = (device_session(&client).await, device_session(&client).await);
    let x = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    for user in [&m, &n, &o] {
        client.join_group(user, &id).await.unwrap();
    }
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();

    // An admin updates and adds, but cannot delete.
    client.update_group(&m, rename(&id)).await.unwrap();
    act(&client, &m, &id, Act::Add, &x).await.unwrap();
    expect(&client, &m, &id, &x, Some(State::Member)).await;
    invalid(client.delete_group(&m, &id).await, NO_DELETE);
    // A kick or ban of a superadmin is accepted and does nothing.
    act(&client, &m, &id, Act::Kick, &s).await.unwrap();
    act(&client, &m, &id, Act::Ban, &s).await.unwrap();
    expect(&client, &m, &id, &s, Some(State::Superadmin)).await;
    // An admin kicks and bans members...
    act(&client, &m, &id, Act::Kick, &n).await.unwrap();
    expect(&client, &m, &id, &n, None).await;
    act(&client, &m, &id, Act::Ban, &o).await.unwrap();
    expect(&client, &m, &id, &o, None).await;
    // ...but not another admin.
    act(&client, &s, &id, Act::Promote, &x).await.unwrap();
    act(&client, &m, &id, Act::Ban, &x).await.unwrap();
    act(&client, &m, &id, Act::Kick, &x).await.unwrap();
    expect(&client, &m, &id, &x, Some(State::Admin)).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn admin_kicks_requests_and_banned_users_and_bans_requests() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let (n, o) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), false, 10).await;
    client.join_group(&m, &id).await.unwrap();
    act(&client, &s, &id, Act::Add, &m).await.unwrap();
    act(&client, &s, &id, Act::Promote, &m).await.unwrap();
    expect(&client, &s, &id, &m, Some(State::Admin)).await;

    // An admin bans a join request: the requester is out, and joining again
    // changes nothing.
    client.join_group(&n, &id).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::JoinRequest)).await;
    act(&client, &m, &id, Act::Ban, &n).await.unwrap();
    expect(&client, &s, &id, &n, None).await;
    client.join_group(&n, &id).await.unwrap();
    expect(&client, &s, &id, &n, None).await;

    // An admin kicks the banned user, which lifts the ban: a new join is a
    // request again.
    act(&client, &m, &id, Act::Kick, &n).await.unwrap();
    client.join_group(&n, &id).await.unwrap();
    expect(&client, &s, &id, &n, Some(State::JoinRequest)).await;

    // An admin kicks a join request.
    client.join_group(&o, &id).await.unwrap();
    act(&client, &m, &id, Act::Kick, &o).await.unwrap();
    expect(&client, &s, &id, &o, None).await;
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
            let demote = client.demote_group_users(user, group, &[]);
            invalid(demote.await, "User IDs must be set.");
        }
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unknown_and_malformed_user_ids() {
    let client = client();
    let s = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    let unknown = [UNKNOWN_ID];

    // A well-formed id of no user is refused by add and ignored by the rest.
    let add = client.add_group_users(&s, &id, &unknown).await;
    invalid(add, "One or more users not found.");
    client.kick_group_users(&s, &id, &unknown).await.unwrap();
    client.ban_group_users(&s, &id, &unknown).await.unwrap();
    client.promote_group_users(&s, &id, &unknown).await.unwrap();
    client.demote_group_users(&s, &id, &unknown).await.unwrap();
    // The nil id and a malformed id are refused by add and kick.
    let message = "User ID must be a valid ID.";
    for bad in [NIL_ID, "not-a-uuid"] {
        invalid(client.add_group_users(&s, &id, &[bad]).await, message);
        invalid(client.kick_group_users(&s, &id, &[bad]).await, message);
    }
    // Adding oneself is accepted and does nothing.
    act(&client, &s, &id, Act::Add, &s).await.unwrap();
    expect(&client, &s, &id, &s, Some(State::Superadmin)).await;
}
