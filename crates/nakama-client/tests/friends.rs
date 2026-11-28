//! Friends against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{
    assert_api_error_message, assert_credential_rejected, client, device_session, unique,
};
use nakama_client::api::friend::State;
use nakama_client::{Client, GrpcCode, Session};
use std::collections::HashMap;

const CURSOR: &str = "Cursor is invalid.";

/// The friends of `session` as `(user id, state)` pairs, sorted by id.
async fn friends(client: &Client, session: &Session, state: Option<State>) -> Vec<(String, State)> {
    let list = client
        .list_friends(session, None, state, None)
        .await
        .unwrap();
    let mut found: Vec<_> = list
        .friends
        .iter()
        .map(|friend| {
            let id = friend.user.as_ref().unwrap().id.clone();
            (id, friend.state().expect("a known friend state"))
        })
        .collect();
    found.sort();
    found
}

/// Makes `one` and `other` friends: an invite, then its acceptance.
async fn befriend(client: &Client, one: &Session, other: &Session) {
    client
        .add_friends(one, &[&other.user_id()], &[], None)
        .await
        .unwrap();
    client
        .add_friends(other, &[&one.user_id()], &[], None)
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn invite_accept_and_states() {
    let client = client();
    let (a, b) = (device_session(&client).await, device_session(&client).await);

    client
        .add_friends(&a, &[&b.user_id()], &[], None)
        .await
        .unwrap();
    assert_eq!(
        friends(&client, &a, None).await,
        [(b.user_id(), State::InviteSent)]
    );
    assert_eq!(
        friends(&client, &b, None).await,
        [(a.user_id(), State::InviteReceived)]
    );

    // Re-adding an already invited user is accepted and changes nothing.
    client
        .add_friends(&a, &[&b.user_id()], &[], Some(r#"{"v":2}"#))
        .await
        .unwrap();
    assert_eq!(
        friends(&client, &a, None).await,
        [(b.user_id(), State::InviteSent)]
    );
    assert_eq!(
        friends(&client, &b, None).await,
        [(a.user_id(), State::InviteReceived)]
    );
    // The new metadata is not stored either.
    let list = client.list_friends(&a, None, None, None).await.unwrap();
    assert_eq!(list.friends[0].metadata, "{}");

    // Accepting is adding back, here by username.
    client
        .add_friends(&b, &[], &[&a.username()], None)
        .await
        .unwrap();
    assert_eq!(
        friends(&client, &a, None).await,
        [(b.user_id(), State::Friend)]
    );
    assert_eq!(
        friends(&client, &b, None).await,
        [(a.user_id(), State::Friend)]
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn invitee_declines_by_deleting_and_may_be_invited_again() {
    let client = client();
    let (a, b) = (device_session(&client).await, device_session(&client).await);
    client
        .add_friends(&a, &[&b.user_id()], &[], None)
        .await
        .unwrap();

    // Deleting an invite as the invitee declines it: both lists are empty.
    client
        .delete_friends(&b, &[&a.user_id()], &[])
        .await
        .unwrap();
    assert!(friends(&client, &a, None).await.is_empty());
    assert!(friends(&client, &b, None).await.is_empty());

    // The inviter may invite again.
    client
        .add_friends(&a, &[&b.user_id()], &[], None)
        .await
        .unwrap();
    assert_eq!(
        friends(&client, &b, None).await,
        [(a.user_id(), State::InviteReceived)]
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_friends_filters_by_state() {
    let client = client();
    let a = device_session(&client).await;
    let (b, c) = (device_session(&client).await, device_session(&client).await);

    // A invites B and C. C accepts by adding A back; B stays pending.
    client
        .add_friends(&a, &[&b.user_id(), &c.user_id()], &[], None)
        .await
        .unwrap();
    client
        .add_friends(&c, &[&a.user_id()], &[], None)
        .await
        .unwrap();

    assert_eq!(
        friends(&client, &a, Some(State::Friend)).await,
        [(c.user_id(), State::Friend)]
    );
    assert_eq!(
        friends(&client, &a, Some(State::InviteSent)).await,
        [(b.user_id(), State::InviteSent)]
    );
    assert!(friends(&client, &a, Some(State::Blocked)).await.is_empty());
    assert!(
        friends(&client, &a, Some(State::InviteReceived))
            .await
            .is_empty()
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn paging_visits_every_friend_once() {
    let client = client();
    let a = device_session(&client).await;
    let mut expected = Vec::new();
    for _ in 0..3 {
        let other = device_session(&client).await;
        befriend(&client, &a, &other).await;
        expected.push(other.user_id());
    }

    let mut seen = Vec::new();
    let mut cursor = String::new();
    let mut pages = 0;
    loop {
        pages += 1;
        let page = client
            .list_friends(&a, Some(1), None, (!cursor.is_empty()).then_some(&cursor))
            .await
            .unwrap();
        seen.extend(
            page.friends
                .iter()
                .map(|f| f.user.as_ref().unwrap().id.clone()),
        );
        cursor = page.cursor;
        if cursor.is_empty() {
            break;
        }
    }

    // The last friend's page already carries the empty cursor: no extra page.
    assert_eq!(pages, 3);
    seen.sort();
    expected.sort();
    assert_eq!(seen, expected);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_friends_rejects_bad_limits_and_cursor() {
    let client = client();
    let a = device_session(&client).await;

    // The server accepts a limit of 1 to 1000.
    let message = "Invalid limit - limit must be between 1 and 1000.";
    let result = client.list_friends(&a, Some(0), None, None).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    let result = client.list_friends(&a, Some(1001), None, None).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);

    // A cursor the server did not issue is refused.
    let result = client.list_friends(&a, None, None, Some("junk")).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, CURSOR);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn block_then_delete() {
    let client = client();
    let (a, b) = (device_session(&client).await, device_session(&client).await);
    client
        .add_friends(&a, &[&b.user_id()], &[], None)
        .await
        .unwrap();

    client
        .block_friends(&a, &[&b.user_id()], &[])
        .await
        .unwrap();
    assert_eq!(
        friends(&client, &a, None).await,
        [(b.user_id(), State::Blocked)]
    );
    // The blocked user loses the relationship: A is gone from B's list.
    assert!(friends(&client, &b, None).await.is_empty());

    // Adding the blocker back, or the blocked user again, is accepted and
    // changes nothing.
    client
        .add_friends(&b, &[&a.user_id()], &[], None)
        .await
        .unwrap();
    assert!(friends(&client, &b, None).await.is_empty());
    client
        .add_friends(&a, &[&b.user_id()], &[], None)
        .await
        .unwrap();
    assert_eq!(
        friends(&client, &a, None).await,
        [(b.user_id(), State::Blocked)]
    );

    client
        .delete_friends(&a, &[&b.user_id()], &[])
        .await
        .unwrap();
    assert!(friends(&client, &a, None).await.is_empty());
    // Deleting someone who is not a friend is accepted.
    client
        .delete_friends(&a, &[&b.user_id()], &[])
        .await
        .unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn add_friends_with_metadata() {
    let client = client();
    let (a, b) = (device_session(&client).await, device_session(&client).await);

    client
        .add_friends(&a, &[&b.user_id()], &[], Some(r#"{"source":"test"}"#))
        .await
        .unwrap();

    // The inviter's edge stores the metadata, re-serialised by the server;
    // the invitee's edge has none.
    let from_a = client.list_friends(&a, None, None, None).await.unwrap();
    assert_eq!(from_a.friends[0].metadata, r#"{"source": "test"}"#);
    let from_b = client.list_friends(&b, None, None, None).await.unwrap();
    assert_eq!(from_b.friends[0].metadata, "{}");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn empty_input_is_pinned() {
    let client = client();
    let a = device_session(&client).await;

    // The server accepts a request that names nobody, and does nothing.
    client.add_friends(&a, &[], &[], None).await.unwrap();
    client.block_friends(&a, &[], &[]).await.unwrap();
    client.delete_friends(&a, &[], &[]).await.unwrap();
    assert!(friends(&client, &a, None).await.is_empty());
}

/// A well-formed random (version 4) UUID that belongs to no user.
fn random_uuid() -> String {
    use std::hash::{BuildHasher, Hasher};
    let state = std::collections::hash_map::RandomState::new();
    let word = |salt: u64| {
        let mut hasher = state.build_hasher();
        hasher.write_u64(salt);
        hasher.finish()
    };
    let hex = format!("{:016x}{:016x}", word(1), word(2));
    format!(
        "{}-{}-4{}-8{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..32]
    )
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn self_add_and_malformed_ids_are_rejected() {
    let client = client();
    let a = device_session(&client).await;

    let result = client.add_friends(&a, &[&a.user_id()], &[], None).await;
    let message = "Cannot add self as friend.";
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);

    // The nil id and a malformed id are refused by add, block and delete.
    let nil = "00000000-0000-0000-0000-000000000000";
    for bad in [nil, "not-an-id"] {
        let message = format!("Invalid user ID '{bad}'.");
        let ids = [bad];
        let add = client.add_friends(&a, &ids, &[], None).await;
        assert_api_error_message(add, 400, GrpcCode::InvalidArgument, &message);
        let block = client.block_friends(&a, &ids, &[]).await;
        assert_api_error_message(block, 400, GrpcCode::InvalidArgument, &message);
        let delete = client.delete_friends(&a, &ids, &[]).await;
        assert_api_error_message(delete, 400, GrpcCode::InvalidArgument, &message);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unknown_targets_are_pinned() {
    let client = client();
    let a = device_session(&client).await;
    let id = random_uuid();
    let name = unique("nobody");

    // A well-formed id of no user is accepted and ignored.
    client.add_friends(&a, &[&id], &[], None).await.unwrap();
    client.block_friends(&a, &[&id], &[]).await.unwrap();
    client.delete_friends(&a, &[&id], &[]).await.unwrap();
    assert!(friends(&client, &a, None).await.is_empty());

    // Only unknown usernames: add and block are rejected, delete is not.
    let message = "No valid ID or username was provided.";
    let result = client.add_friends(&a, &[], &[&name], None).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    let result = client.block_friends(&a, &[], &[&name]).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    client.delete_friends(&a, &[], &[&name]).await.unwrap();
    assert!(friends(&client, &a, None).await.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn friends_of_friends_lists_second_degree() {
    let client = client();
    let a = device_session(&client).await;
    let (b, c) = (device_session(&client).await, device_session(&client).await);
    for (one, other) in [(&a, &b), (&b, &c)] {
        client
            .add_friends(one, &[&other.user_id()], &[], None)
            .await
            .unwrap();
        client
            .add_friends(other, &[&one.user_id()], &[], None)
            .await
            .unwrap();
    }

    let list = client
        .list_friends_of_friends(&a, None, None)
        .await
        .unwrap();

    assert_eq!(list.cursor, "");
    assert_eq!(list.friends_of_friends.len(), 1);
    let entry = &list.friends_of_friends[0];
    assert_eq!(entry.referrer, b.user_id());
    assert_eq!(entry.user.as_ref().unwrap().id, c.user_id());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn friends_of_friends_limit_cursor_and_referrers() {
    let client = client();
    let (a, b, c) = (
        device_session(&client).await,
        device_session(&client).await,
        device_session(&client).await,
    );
    let d = device_session(&client).await;
    // A is friends with B and C, who are both friends with D.
    for (one, other) in [(&a, &b), (&a, &c), (&b, &d), (&c, &d)] {
        befriend(&client, one, other).await;
    }

    // D is listed once per referrer.
    let list = client
        .list_friends_of_friends(&a, Some(100), None)
        .await
        .unwrap();
    let mut referrers: Vec<_> = list
        .friends_of_friends
        .iter()
        .map(|entry| {
            assert_eq!(entry.user.as_ref().unwrap().id, d.user_id());
            entry.referrer.clone()
        })
        .collect();
    referrers.sort();
    let mut expected = [b.user_id(), c.user_id()];
    expected.sort();
    assert_eq!(referrers, expected);
    assert_eq!(list.cursor, "");

    // The limit is 1 to 100, not the 1 to 1000 of list_friends.
    let message = "Invalid limit - limit must be between 1 and 100.";
    for limit in [0, -1, 101, 1000] {
        let result = client.list_friends_of_friends(&a, Some(limit), None).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    }
    let one = client.list_friends_of_friends(&a, Some(1), None).await;
    assert_eq!(one.unwrap().friends_of_friends.len(), 1);
    // The default page holds up to 10 entries, so both fit.
    let default = client.list_friends_of_friends(&a, None, None).await;
    assert_eq!(default.unwrap().friends_of_friends.len(), 2);

    let result = client.list_friends_of_friends(&a, None, Some("junk")).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, CURSOR);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn imports_reject_fake_tokens() {
    let client = client();
    let a = device_session(&client).await;
    let b = device_session(&client).await;
    let mut refreshed = client.session_refreshed();
    client
        .add_friends(&a, &[&b.user_id()], &[], None)
        .await
        .unwrap();

    let result = client
        .import_facebook_friends(&a, &unique("fb-token"), HashMap::new(), Some(true))
        .await;
    let message = "Could not authenticate Facebook profile.";
    assert_credential_rejected(result, message, &mut refreshed);
    // The reset runs only after Facebook accepts the token, so the rejected
    // import left the friend list as it was.
    assert_eq!(
        friends(&client, &a, None).await,
        [(b.user_id(), State::InviteSent)]
    );

    // The test server has no Steam configuration.
    let result = client
        .import_steam_friends(&a, &unique("steam-token"), HashMap::new(), None)
        .await;
    let message = "Steam authentication is not configured.";
    assert_api_error_message(result, 400, GrpcCode::FailedPrecondition, message);
}
