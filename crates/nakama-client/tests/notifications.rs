//! Notifications against a live Nakama server; run with `cargo xtask itest`.
//!
//! The friend request is the only client-side way to leave a stored
//! notification: Nakama 3.42 stores one for the invited user, with code -2.

mod common;

use common::{assert_api_error_message, client, device_session};
use nakama_client::api::NotificationList;
use nakama_client::{Client, GrpcCode, Session};

/// The code of the "wants to add you as a friend" notification.
const FRIEND_REQUEST_CODE: i32 = -2;
const BAD_LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";

/// `inviter` sends a friend request to `target`.
async fn invite(client: &Client, inviter: &Session, target: &Session) {
    client
        .add_friends(inviter, &[&target.user_id()], &[], None)
        .await
        .unwrap();
}

/// The sender ids of a list, in server order.
fn senders(list: &NotificationList) -> Vec<&str> {
    list.notifications
        .iter()
        .map(|n| n.sender_id.as_str())
        .collect()
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn friend_request_leaves_a_stored_notification() {
    let client = client();
    let (a, b) = (device_session(&client).await, device_session(&client).await);

    invite(&client, &a, &b).await;

    let list = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert_eq!(list.notifications.len(), 1);
    let n = &list.notifications[0];
    assert!(!n.id.is_empty());
    assert_eq!(n.code, FRIEND_REQUEST_CODE);
    assert!(n.persistent);
    assert_eq!(n.sender_id, a.user_id());
    assert_eq!(
        n.subject,
        format!("{} wants to add you as a friend", a.username())
    );
    assert_eq!(n.content, format!(r#"{{"username": "{}"}}"#, a.username()));
    assert!(n.create_time.is_some());
    assert!(!list.cacheable_cursor.is_empty());
    // The inviter gets nothing.
    let own = client.list_notifications(&a, Some(10), None).await.unwrap();
    assert!(own.notifications.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn limit_defaults_to_one_and_accepts_one_to_one_hundred() {
    let client = client();
    let b = device_session(&client).await;
    let mut inviters = Vec::new();
    for _ in 0..2 {
        let c = device_session(&client).await;
        invite(&client, &c, &b).await;
        inviters.push(c.user_id());
    }

    let default = client.list_notifications(&b, None, None).await.unwrap();
    let one = client.list_notifications(&b, Some(1), None).await.unwrap();
    let hundred = client
        .list_notifications(&b, Some(100), None)
        .await
        .unwrap();

    // Oldest first.
    assert_eq!(senders(&default), [inviters[0].as_str()]);
    assert_eq!(senders(&one), [inviters[0].as_str()]);
    assert_eq!(
        senders(&hundred),
        [inviters[0].as_str(), inviters[1].as_str()]
    );
    // The cursor of a one-item page leads to the next notification.
    let next = client
        .list_notifications(&b, Some(100), Some(&one.cacheable_cursor))
        .await
        .unwrap();
    assert_eq!(senders(&next), [inviters[1].as_str()]);
    for limit in [0, -1, 101, 1000] {
        let result = client.list_notifications(&b, Some(limit), None).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, BAD_LIMIT);
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn cacheable_cursor_returns_only_newer() {
    let client = client();
    let (a, b, c) = (
        device_session(&client).await,
        device_session(&client).await,
        device_session(&client).await,
    );
    invite(&client, &a, &b).await;
    let first = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert_eq!(senders(&first), [a.user_id().as_str()]);

    // Nothing is newer yet.
    let cursor = first.cacheable_cursor.as_str();
    let none = client.list_notifications(&b, Some(10), Some(cursor)).await;
    assert!(none.unwrap().notifications.is_empty());

    invite(&client, &c, &b).await;
    let newer = client.list_notifications(&b, Some(10), Some(cursor)).await;
    let newer = newer.unwrap();

    assert_eq!(senders(&newer), [c.user_id().as_str()]);
    assert_ne!(newer.cacheable_cursor, first.cacheable_cursor);
    let all = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert_eq!(senders(&all), [a.user_id().as_str(), c.user_id().as_str()]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn a_cursor_the_server_did_not_issue_is_an_internal_error() {
    let client = client();
    let b = device_session(&client).await;

    let result = client
        .list_notifications(&b, Some(10), Some("garbage"))
        .await;

    assert_api_error_message(
        result,
        500,
        GrpcCode::Internal,
        "Error retrieving notifications.",
    );
    // An empty cursor is the same as none.
    let empty = client.list_notifications(&b, Some(10), Some("")).await;
    assert!(empty.unwrap().notifications.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_removes_it() {
    let client = client();
    let (a, b, c) = (
        device_session(&client).await,
        device_session(&client).await,
        device_session(&client).await,
    );
    invite(&client, &a, &b).await;
    invite(&client, &c, &b).await;
    let list = client.list_notifications(&b, Some(10), None).await.unwrap();
    let (first, second) = (&list.notifications[0].id, &list.notifications[1].id);

    client.delete_notifications(&b, &[first]).await.unwrap();

    let after = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert_eq!(senders(&after), [c.user_id().as_str()]);
    // Deleting it again, or listing several ids with a duplicate, is accepted.
    client.delete_notifications(&b, &[first]).await.unwrap();
    client
        .delete_notifications(&b, &[second, second])
        .await
        .unwrap();
    let empty = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert!(empty.notifications.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_ignores_unknown_and_foreign_ids_but_rejects_malformed_ones() {
    let client = client();
    let (a, b) = (device_session(&client).await, device_session(&client).await);
    invite(&client, &a, &b).await;
    let id = &client
        .list_notifications(&b, Some(10), None)
        .await
        .unwrap()
        .notifications[0]
        .id;
    let message = "Error while deleting notifications.";

    // A well-formed id that names no notification, the nil UUID, no ids at
    // all, and another user's notification id are all accepted and change
    // nothing.
    let unknown = "6f1f6f6e-4b5e-4a7e-9d1b-1b2c3d4e5f60";
    let nil = "00000000-0000-0000-0000-000000000000";
    client
        .delete_notifications(&b, &[unknown, nil])
        .await
        .unwrap();
    client.delete_notifications(&b, &[]).await.unwrap();
    client.delete_notifications(&a, &[id]).await.unwrap();
    let list = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert_eq!(list.notifications.len(), 1);

    // A malformed id fails the whole call, even next to a real one.
    let result = client.delete_notifications(&b, &["nope"]).await;
    assert_api_error_message(result, 500, GrpcCode::Internal, message);
    let result = client.delete_notifications(&b, &[id, "nope"]).await;
    assert_api_error_message(result, 500, GrpcCode::Internal, message);
    let list = client.list_notifications(&b, Some(10), None).await.unwrap();
    assert_eq!(list.notifications.len(), 1);
}
