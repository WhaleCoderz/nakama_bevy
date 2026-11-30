//! Group lifecycle and lists against a live Nakama server; run with
//! `cargo xtask itest`. Membership and roles are in `group_members.rs`.
//!
//! S is the creator (superadmin) of each group; M and N are other fresh
//! device users.

mod common;

use common::{
    Act, LIMIT, NIL_ID, NO_DELETE, NO_PERMISSION, NO_UPDATE, UNKNOWN_ID, act,
    assert_api_error_message, client, create, device_session, expect, find, invalid, lgroups,
    not_found, page, rename, request, server_url, ugroups, unique,
};
use nakama_client::api::group_user_list::group_user::State;
use nakama_client::api::user_group_list::user_group;
use nakama_client::api::{CreateGroupRequest, ListGroupsRequest, UpdateGroupRequest};
use nakama_client::transport::{HttpMethod, HttpRequest, HttpTransport, ReqwestTransport};
use nakama_client::{Client, Error, GrpcCode, Session};
use std::time::Duration;

const BAD_ID: &str = "Group ID must be a valid ID.";

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn create_returns_the_group_and_creator_is_superadmin() {
    let client = client();
    let s = device_session(&client).await;
    let name = unique("grp");
    let described = CreateGroupRequest {
        description: "A group".to_owned(),
        ..request(&name, true, 10)
    };
    let group = client.create_group(&s, described).await.unwrap();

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
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn create_validates_name_and_max_count() {
    let client = client();
    let s = device_session(&client).await;
    let name = unique("grp");
    create(&client, &s, &name, true, 10).await;

    // A max_count of 0 means the server default of 100.
    let default = client.create_group(&s, request(&unique("grp"), true, 0));
    assert_eq!(default.await.unwrap().max_count, 100);
    let negative = client.create_group(&s, request(&unique("grp"), true, -1));
    invalid(negative.await, "Group max count must be >= 1 when set.");
    let empty = client.create_group(&s, request("", true, 10));
    invalid(empty.await, "Group name must be set.");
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

/// The names `list_groups` returns for a `name` filter, sorted.
async fn by_name(client: &Client, s: &Session, name: &str) -> Vec<String> {
    let list = lgroups(client, s, Some(name), None, None, None, Some(100), None).await;
    let mut names: Vec<_> = list.groups.into_iter().map(|g| g.name).collect();
    names.sort();
    names
}

/// A request for `name` (a `name` filter, or none) with one more field set.
fn filter(name: Option<&str>, set: impl FnOnce(&mut ListGroupsRequest)) -> ListGroupsRequest {
    let mut request = ListGroupsRequest {
        name: name.unwrap_or_default().to_owned(),
        ..Default::default()
    };
    set(&mut request);
    request
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn non_ascii_name_filters() {
    let client = client();
    let s = device_session(&client).await;
    let prefix = unique("grp");
    let name = format!("{prefix} Clã dos Ventos");
    create(&client, &s, &name, true, 10).await;
    let found = [name.clone()];
    let none: [String; 0] = [];

    // Case is ignored beyond ASCII, `_` is one character (not one byte), and
    // `%` is any run, in the middle of a name too.
    assert_eq!(
        by_name(&client, &s, &format!("{prefix} CLÃ DOS VENTOS")).await,
        found
    );
    assert_eq!(
        by_name(&client, &s, &format!("{prefix} clã dos ventos")).await,
        found
    );
    assert_eq!(
        by_name(&client, &s, &format!("{prefix} Cl_ dos Ventos")).await,
        found
    );
    assert_eq!(
        by_name(&client, &s, &format!("{prefix} Cl%Ventos")).await,
        found
    );
    assert_eq!(by_name(&client, &s, &format!("{prefix} Clã%")).await, found);
    // Accents are not folded, and the match is of the whole name.
    assert_eq!(
        by_name(&client, &s, &format!("{prefix} Cla dos Ventos")).await,
        none
    );
    assert_eq!(by_name(&client, &s, &format!("{prefix} Clã")).await, none);
}

/// Updates `id` as `s`, with `change` applied to a request that names only
/// the group.
async fn edit(
    client: &Client,
    s: &Session,
    id: &str,
    change: impl FnOnce(&mut UpdateGroupRequest),
) -> Result<(), Error> {
    let mut update = UpdateGroupRequest {
        group_id: id.to_owned(),
        ..Default::default()
    };
    change(&mut update);
    client.update_group(s, update).await
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn update_one_field_keeps_the_rest() {
    let client = client();
    let s = device_session(&client).await;
    let name = unique("grp");
    let id = create(&client, &s, &name, true, 10).await;

    edit(&client, &s, &id, |u| {
        u.description = Some("changed".to_owned())
    })
    .await
    .unwrap();
    let group = find(&client, &s, &name).await.unwrap();
    assert_eq!(group.name, name);
    assert_eq!(group.lang_tag, "pt");
    assert_eq!(group.description, "changed");
    assert_eq!(group.open, Some(true));

    edit(&client, &s, &id, |u| u.open = Some(false))
        .await
        .unwrap();
    let group = find(&client, &s, &name).await.unwrap();
    assert_eq!(group.open, Some(false));
    assert_eq!(group.description, "changed");

    // An empty description is applied.
    edit(&client, &s, &id, |u| u.description = Some(String::new()))
        .await
        .unwrap();
    assert_eq!(find(&client, &s, &name).await.unwrap().description, "");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn update_rejects_bad_input() {
    let client = client();
    let s = device_session(&client).await;
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    let other = unique("grp");
    create(&client, &device_session(&client).await, &other, true, 10).await;

    let empty = edit(&client, &s, &id, |u| u.name = Some(String::new()));
    invalid(empty.await, "Group name cannot be empty.");
    let empty = edit(&client, &s, &id, |u| u.lang_tag = Some(String::new()));
    invalid(empty.await, "Group language cannot be empty.");
    let nothing = edit(&client, &s, &id, |_| ());
    invalid(nothing.await, "Specify at least one field to update.");
    let taken = edit(&client, &s, &id, |u| u.name = Some(other));
    invalid(taken.await, "Group name is in use.");
    for unknown in [UNKNOWN_ID, NIL_ID] {
        not_found(client.update_group(&s, rename(unknown)).await, NO_UPDATE);
    }
}

/// S, M, and three groups `{prefix} a|b|c` in language `lang` (a and c open;
/// b closed). M joins a, so a has two members and b and c one.
async fn seed(client: &Client) -> (Session, String, String) {
    let s = device_session(client).await;
    let prefix = unique("grp");
    let lang: String = unique("l").chars().rev().take(12).collect();
    for (suffix, open) in [("a", true), ("b", false), ("c", true)] {
        let group = CreateGroupRequest {
            lang_tag: lang.clone(),
            ..request(&format!("{prefix} {suffix}"), open, 10)
        };
        client.create_group(&s, group).await.unwrap();
    }
    let a = find(client, &s, &format!("{prefix} a")).await.unwrap();
    client
        .join_group(&device_session(client).await, &a.id)
        .await
        .unwrap();
    (s, prefix, lang)
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_groups_lang_open_and_members_combine() {
    let client = client();
    let (s, prefix, lang) = seed(&client).await;
    let named = |suffix: &str| format!("{prefix} {suffix}");
    // `members` is a maximum: it keeps groups with at most that many members.
    let (c, s, l) = (&client, &s, &lang);
    let by = move |open, members| async move {
        let list = lgroups(c, s, None, Some(l), members, open, Some(100), None);
        let mut names: Vec<_> = list.await.groups.into_iter().map(|g| g.name).collect();
        names.sort();
        names
    };

    assert_eq!(by(None, None).await, [named("a"), named("b"), named("c")]);
    assert_eq!(by(Some(false), None).await, [named("b")]);
    assert_eq!(by(Some(true), None).await, [named("a"), named("c")]);
    assert_eq!(by(None, Some(1)).await, [named("b"), named("c")]);
    assert_eq!(
        by(None, Some(2)).await,
        [named("a"), named("b"), named("c")]
    );
    assert_eq!(by(None, Some(0)).await, Vec::<String>::new());
    assert_eq!(by(Some(true), Some(1)).await, [named("c")]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_groups_name_matching_and_exclusivity() {
    let client = client();
    let (s, prefix, _) = seed(&client).await;
    let named = |suffix: &str| format!("{prefix} {suffix}");
    let all = [named("a"), named("b"), named("c")];

    // `name` ignores case, `%` and `_` are wildcards, and leading `%` and
    // spaces are dropped.
    assert_eq!(by_name(&client, &s, &format!("{prefix}%")).await, all);
    assert_eq!(by_name(&client, &s, &named("A")).await, [named("a")]);
    assert_eq!(
        by_name(&client, &s, &format!("%{}", named("a"))).await,
        [named("a")]
    );
    assert_eq!(
        by_name(&client, &s, &format!(" {}", named("a"))).await,
        [named("a")]
    );
    assert_eq!(by_name(&client, &s, &named("_")).await, all);

    // `name` does not combine with any other filter.
    let message = "name filter cannot be combined with any other filter";
    let name = Some(format!("{prefix}%"));
    let name = name.as_deref();
    invalid(
        client
            .list_groups(&s, filter(name, |r| r.lang_tag = "pt".to_owned()))
            .await,
        message,
    );
    invalid(
        client
            .list_groups(&s, filter(name, |r| r.open = Some(true)))
            .await,
        message,
    );
    invalid(
        client
            .list_groups(&s, filter(name, |r| r.members = Some(1)))
            .await,
        message,
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_groups_pages_and_limits() {
    let client = client();
    let (s, prefix, _) = seed(&client).await;
    let name = format!("{prefix}%");
    let name = Some(name.as_str());

    // The default page holds one group; the cursor leads to the next.
    let first = lgroups(&client, &s, name, None, None, None, None, None).await;
    assert_eq!(first.groups.len(), 1);
    assert_eq!(first.groups[0].name, format!("{prefix} a"));
    assert!(!first.cursor.is_empty());
    let cursor = Some(first.cursor.as_str());
    let second = lgroups(&client, &s, name, None, None, None, Some(1), cursor).await;
    assert_eq!(second.groups[0].name, format!("{prefix} b"));
    let all = lgroups(&client, &s, name, None, None, None, Some(100), None).await;
    assert_eq!(all.groups.len(), 3);
    assert_eq!(all.cursor, "");
    for limit in [0, 101, -1] {
        let list = client.list_groups(&s, filter(name, |r| r.limit = Some(limit)));
        invalid(list.await, LIMIT);
    }
    let garbage = ListGroupsRequest {
        cursor: "garbage".to_owned(),
        ..Default::default()
    };
    let garbage = client.list_groups(&s, garbage);
    let message = "Error while trying to list groups.";
    assert_api_error_message(garbage.await, 500, GrpcCode::Internal, message);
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
    let last = client.leave_group(&s, &id);
    invalid(
        last.await,
        "Cannot leave group when you are the last superadmin.",
    );
    client.leave_group(&m, &id).await.unwrap();
    client.leave_group(&s, &id).await.unwrap();
    assert!(find(&client, &s, &name).await.is_none());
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
    let late = device_session(&client).await;
    invalid(client.join_group(&late, &id).await, full);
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

/// Asserts the 301 the server answers for a path with an empty segment.
fn assert_redirect_not_followed<T: std::fmt::Debug>(result: Result<T, Error>) {
    match result {
        Err(Error::Api {
            status: 301,
            code: GrpcCode::Unknown,
            message,
        }) if message.starts_with("the server answered with a redirect") => {}
        other => panic!("expected the 301 redirect error, got {other:?}"),
    }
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
    // reach no route: the server redirects `/v2/group//join` to the cleaned
    // path, which the client does not follow.
    let unset = "Group ID must be set.";
    invalid(client.update_group(&s, rename("")).await, unset);
    invalid(client.delete_group(&s, "").await, unset);
    let join = client.join_group(&s, "").await;
    assert_redirect_not_followed(join);
    let add = client.add_group_users(&s, "", &[&s.user_id()]).await;
    assert_redirect_not_followed(add);

    // A well-formed id of no group, and the nil id.
    for unknown in [UNKNOWN_ID, NIL_ID] {
        not_found(client.join_group(&s, unknown).await, "Group not found.");
    }
}

/// The member user ids of a group user list, sorted.
fn member_ids(list: &nakama_client::api::GroupUserList) -> Vec<String> {
    let mut ids: Vec<_> = list
        .group_users
        .iter()
        .map(|member| member.user.as_ref().unwrap().id.clone())
        .collect();
    ids.sort();
    ids
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn group_user_list_pages_and_filters() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();
    client
        .join_group(&device_session(&client).await, &id)
        .await
        .unwrap();

    let all = page(&client, &s, &id, None, None, None).await;
    assert_eq!(all.group_users.len(), 3);
    assert_eq!(all.cursor, "");
    // Any user may list the members, a member or not.
    let outsider = device_session(&client).await;
    let seen = page(&client, &outsider, &id, None, None, None).await;
    assert_eq!(seen.group_users.len(), 3);
    let first = page(&client, &s, &id, Some(1), None, None).await;
    assert_eq!(first.group_users.len(), 1);
    assert!(!first.cursor.is_empty());
    let next = page(&client, &s, &id, Some(100), None, Some(&first.cursor)).await;
    assert_eq!(next.group_users.len(), 2);
    // The two pages are disjoint and together hold every member.
    let mut paged = [member_ids(&first), member_ids(&next)].concat();
    paged.sort();
    paged.dedup();
    assert_eq!(paged, member_ids(&all));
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
    for limit in [0, 101, -1] {
        let list = client.list_group_users(&s, &id, Some(limit), None, None);
        invalid(list.await, LIMIT);
    }
    let junk = client.list_group_users(&s, &id, None, None, Some("junk"));
    invalid(junk.await, "Cursor is invalid.");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn user_group_list_filters_and_limits() {
    let client = client();
    let (s, m) = (device_session(&client).await, device_session(&client).await);
    let id = create(&client, &s, &unique("grp"), true, 10).await;
    client.join_group(&m, &id).await.unwrap();

    // Any user's groups are listed, and they filter by role.
    let uid = m.user_id();
    let mine = |state| ugroups(&client, &s, &uid, None, state, None);
    assert_eq!(mine(None).await.user_groups.len(), 1);
    let member = Some(user_group::State::Member);
    assert_eq!(mine(member).await.user_groups.len(), 1);
    let admin = Some(user_group::State::Admin);
    assert_eq!(mine(admin).await.user_groups.len(), 0);
    let nobody = ugroups(&client, &s, UNKNOWN_ID, None, None, None).await;
    assert!(nobody.user_groups.is_empty());
    for limit in [0, 101, -1] {
        let list = client.list_user_groups(&s, &s.user_id(), Some(limit), None, None);
        invalid(list.await, LIMIT);
    }
    let junk = client.list_user_groups(&s, &s.user_id(), None, None, Some("junk"));
    invalid(junk.await, "Cursor is invalid.");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn empty_name_and_lang_tag_keys_mean_no_filter() {
    let client = client();
    let s = device_session(&client).await;
    create(&client, &s, &unique("grp"), true, 10).await;
    // The struct form sends no key for an empty `name` or `lang_tag`. Here the
    // keys are sent empty, alone and together, as 4a's `Some("")` did.
    for keys in ["name=", "lang_tag=", "name=&lang_tag="] {
        let request = HttpRequest {
            method: HttpMethod::Get,
            url: format!("{}/v2/group?{keys}&limit=1", server_url()),
            headers: vec![("Authorization".to_owned(), format!("Bearer {}", s.token()))],
            body: None,
            timeout: Duration::from_secs(10),
        };

        let response = ReqwestTransport::with_default_tls()
            .unwrap()
            .send(request)
            .await
            .unwrap();

        assert_eq!(response.status, 200, "{keys}");
        let list: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(list["groups"].as_array().map(Vec::len), Some(1), "{keys}");
    }
}
