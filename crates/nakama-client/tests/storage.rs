//! Storage against a live Nakama server; run with `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, device_session, invalid, unique};
use nakama_client::api::{
    DeleteStorageObjectId, ReadStorageObjectId, StorageObject, StorageObjectList,
    StoragePermissionRead, StoragePermissionWrite, WriteStorageObject,
};
use nakama_client::{Client, GrpcCode, Session};
use serde_json::{Value, json};

const STALE: &str = "Storage write rejected - version check failed.";
const NOT_OBJECT: &str = "Value must be a JSON object.";
const WRITE_DENIED: &str = "Storage write rejected - permission denied.";
const DELETE_REJECTED: &str =
    "Storage delete rejected - not found, version check failed, or permission denied.";
const LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";
const BAD_USER: &str = "Invalid user ID - make sure user ID is a valid UUID.";
const BAD_CURSOR: &str = "Malformed cursor was used.";
const BAD_NAME: &str = "Invalid collection or key value supplied. They must be set.";

fn object(collection: &str, key: &str, value: &str) -> WriteStorageObject {
    WriteStorageObject {
        collection: collection.to_owned(),
        key: key.to_owned(),
        value: value.to_owned(),
        ..Default::default()
    }
}

fn with_permissions(
    mut object: WriteStorageObject,
    read: StoragePermissionRead,
    write: StoragePermissionWrite,
) -> WriteStorageObject {
    object.permission_read = Some(read.into());
    object.permission_write = Some(write.into());
    object
}

fn with_version(mut object: WriteStorageObject, version: &str) -> WriteStorageObject {
    object.version = version.to_owned();
    object
}

/// Writes `objects` as `session` and returns each ack's version.
async fn write(c: &Client, session: &Session, objects: Vec<WriteStorageObject>) -> Vec<String> {
    let acks = c.write_storage_objects(session, objects).await.unwrap();
    acks.acks.into_iter().map(|ack| ack.version).collect()
}

fn id(collection: &str, key: &str, owner: &Session) -> ReadStorageObjectId {
    ReadStorageObjectId {
        collection: collection.to_owned(),
        key: key.to_owned(),
        user_id: owner.user_id(),
    }
}

/// What `viewer` reads of `owner`'s object.
async fn read(
    c: &Client,
    viewer: &Session,
    collection: &str,
    key: &str,
    owner: &Session,
) -> Vec<StorageObject> {
    let ids = vec![id(collection, key, owner)];
    c.read_storage_objects(viewer, ids).await.unwrap().objects
}

fn delete_id(collection: &str, key: &str, version: &str) -> DeleteStorageObjectId {
    DeleteStorageObjectId {
        collection: collection.to_owned(),
        key: key.to_owned(),
        version: version.to_owned(),
    }
}

/// The keys of `list`, sorted: the server's order is not part of the contract.
fn keys(list: &StorageObjectList) -> Vec<&str> {
    let mut keys: Vec<&str> = list.objects.iter().map(|o| o.key.as_str()).collect();
    keys.sort_unstable();
    keys
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn write_then_read_round_trips() {
    let c = client();
    let a = device_session(&c).await;
    let collection = unique("saves");

    let versions = write(&c, &a, vec![object(&collection, "slot1", r#"{"hp":10}"#)]).await;

    assert_eq!(versions.len(), 1);
    assert!(!versions[0].is_empty());
    let read = read(&c, &a, &collection, "slot1", &a).await;
    assert_eq!(read.len(), 1);
    assert_eq!(read[0].version, versions[0]);
    assert_eq!(read[0].user_id, a.user_id());
    assert_eq!(
        serde_json::from_str::<Value>(&read[0].value).unwrap(),
        json!({"hp": 10})
    );
    let missing = self::read(&c, &a, &collection, "other", &a).await;
    assert!(missing.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn version_guards_writes() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");
    let first = write(&c, &a, vec![object(&col, "k", r#"{"n":1}"#)])
        .await
        .remove(0);

    let stale = with_version(object(&col, "k", r#"{"n":2}"#), "stale");
    let result = c.write_storage_objects(&a, vec![stale]).await;
    assert_api_error_message(result, 400, GrpcCode::FailedPrecondition, STALE);
    let star = with_version(object(&col, "k", r#"{"n":2}"#), "*");
    let result = c.write_storage_objects(&a, vec![star]).await;
    assert_api_error_message(result, 400, GrpcCode::FailedPrecondition, STALE);
    let on_missing = with_version(object(&col, "new", "{}"), "abc");
    let result = c.write_storage_objects(&a, vec![on_missing]).await;
    assert_api_error_message(result, 400, GrpcCode::FailedPrecondition, STALE);
    let if_none = with_version(object(&col, "new", "{}"), "*");
    assert_eq!(write(&c, &a, vec![if_none]).await.len(), 1);

    let right = with_version(object(&col, "k", r#"{"n":2}"#), &first);
    let second = write(&c, &a, vec![right]).await.remove(0);
    assert_ne!(second, first);
    let stored = read(&c, &a, &col, "k", &a).await;
    assert_eq!(stored[0].version, second);
    let overwrite = write(&c, &a, vec![object(&col, "k", r#"{"n":3}"#)]).await;
    assert_ne!(overwrite[0], second);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn value_must_be_a_json_object() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");

    for value in ["[1]", "5", "\"x\"", "not json", "null"] {
        let result = c
            .write_storage_objects(&a, vec![object(&col, "k", value)])
            .await;
        invalid(result, NOT_OBJECT);
    }
    for (collection, key) in [("", "k"), (col.as_str(), "")] {
        let result = c
            .write_storage_objects(&a, vec![object(collection, key, "{}")])
            .await;
        invalid(result, BAD_NAME);
    }
    let stored = c.write_storage_objects(&a, vec![]).await.unwrap();
    assert!(stored.acks.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn permissions_control_other_readers() {
    let c = client();
    let (a, b) = (device_session(&c).await, device_session(&c).await);
    let col = unique("saves");
    let public = with_permissions(
        object(&col, "pub", r#"{"a":1}"#),
        StoragePermissionRead::PublicRead,
        StoragePermissionWrite::OwnerWrite,
    );
    let owner = with_permissions(
        object(&col, "own", "{}"),
        StoragePermissionRead::OwnerRead,
        StoragePermissionWrite::OwnerWrite,
    );
    let hidden = with_permissions(
        object(&col, "none", "{}"),
        StoragePermissionRead::NoRead,
        StoragePermissionWrite::OwnerWrite,
    );
    write(
        &c,
        &a,
        vec![public, owner, hidden, object(&col, "default", "{}")],
    )
    .await;

    let seen = read(&c, &b, &col, "pub", &a).await;
    assert_eq!(
        seen[0].permission_read(),
        Some(StoragePermissionRead::PublicRead)
    );
    assert_eq!(
        seen[0].permission_write(),
        Some(StoragePermissionWrite::OwnerWrite)
    );
    for key in ["own", "none", "default"] {
        assert!(read(&c, &b, &col, key, &a).await.is_empty(), "{key}");
    }
    assert!(read(&c, &a, &col, "none", &a).await.is_empty());
    let own = read(&c, &a, &col, "default", &a).await;
    assert_eq!(
        own[0].permission_read(),
        Some(StoragePermissionRead::OwnerRead)
    );
    assert_eq!(
        own[0].permission_write(),
        Some(StoragePermissionWrite::OwnerWrite)
    );
    let no_owner = ReadStorageObjectId {
        user_id: String::new(),
        ..id(&col, "pub", &a)
    };
    assert!(
        c.read_storage_objects(&a, vec![no_owner])
            .await
            .unwrap()
            .objects
            .is_empty()
    );
    let bad_owner = ReadStorageObjectId {
        user_id: "zz".to_owned(),
        ..id(&col, "pub", &a)
    };
    invalid(c.read_storage_objects(&a, vec![bad_owner]).await, BAD_USER);
    let mut bad_read = object(&col, "bad", "{}");
    bad_read.permission_read = Some(9);
    let message = "Invalid Read permission supplied. It must be either 0, 1 or 2.";
    invalid(c.write_storage_objects(&a, vec![bad_read]).await, message);
    let mut bad_write = object(&col, "bad", "{}");
    bad_write.permission_write = Some(9);
    let message = "Invalid Write permission supplied. It must be either 0 or 1.";
    invalid(c.write_storage_objects(&a, vec![bad_write]).await, message);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn no_write_blocks_client_updates() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");
    let locked = with_permissions(
        object(&col, "k", "{}"),
        StoragePermissionRead::OwnerRead,
        StoragePermissionWrite::NoWrite,
    );
    write(&c, &a, vec![locked]).await;

    let result = c
        .write_storage_objects(&a, vec![object(&col, "k", r#"{"n":2}"#)])
        .await;
    invalid(result, WRITE_DENIED);
    let result = c
        .delete_storage_objects(&a, vec![delete_id(&col, "k", "")])
        .await;
    invalid(result, DELETE_REJECTED);
    let stored = read(&c, &a, &col, "k", &a).await;
    assert_eq!(
        stored[0].permission_write(),
        Some(StoragePermissionWrite::NoWrite)
    );
    assert_eq!(
        serde_json::from_str::<Value>(&stored[0].value).unwrap(),
        json!({})
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_pages_every_object_once() {
    let c = client();
    let (a, b) = (device_session(&c).await, device_session(&c).await);
    let col = unique("saves");
    let public = |key: &str| {
        let write = StoragePermissionWrite::OwnerWrite;
        with_permissions(
            object(&col, key, "{}"),
            StoragePermissionRead::PublicRead,
            write,
        )
    };
    write(
        &c,
        &a,
        vec![
            public("a"),
            public("b"),
            public("c"),
            object(&col, "private", "{}"),
        ],
    )
    .await;
    write(&c, &b, vec![public("bpub")]).await;

    let mut seen = Vec::new();
    let mut cursor = String::new();
    loop {
        let after = (!cursor.is_empty()).then_some(cursor.as_str());
        let page = c
            .list_storage_objects(&a, &col, None, Some(1), after)
            .await
            .unwrap();
        assert_eq!(page.objects.len(), 1);
        seen.extend(keys(&page).into_iter().map(str::to_owned));
        cursor = page.cursor;
        if cursor.is_empty() {
            break;
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, ["a", "b", "bpub", "c"]);

    let default = c
        .list_storage_objects(&a, &col, None, None, None)
        .await
        .unwrap();
    assert_eq!(keys(&default), ["a"]);
    assert!(!default.cursor.is_empty());
    let mine = c
        .list_storage_objects(&a, &col, Some(&a.user_id()), Some(100), None)
        .await
        .unwrap();
    assert_eq!(keys(&mine), ["a", "b", "c", "private"]);
    let theirs = c
        .list_storage_objects(&b, &col, Some(&a.user_id()), Some(100), None)
        .await
        .unwrap();
    assert_eq!(keys(&theirs), ["a", "b", "c"]);
    let others = c
        .list_storage_objects(&a, &col, Some(&b.user_id()), None, None)
        .await
        .unwrap();
    assert_eq!(keys(&others), ["bpub"]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_rejects_bad_arguments() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");

    for limit in [0, 101, -1] {
        invalid(
            c.list_storage_objects(&a, &col, None, Some(limit), None)
                .await,
            LIMIT,
        );
    }
    for limit in [1, 100] {
        assert!(
            c.list_storage_objects(&a, &col, None, Some(limit), None)
                .await
                .is_ok()
        );
    }
    invalid(
        c.list_storage_objects(&a, &col, Some("zz"), None, None)
            .await,
        BAD_USER,
    );
    invalid(
        c.list_storage_objects(&a, &col, None, None, Some("zzz"))
            .await,
        BAD_CURSOR,
    );
    let unknown = c
        .list_storage_objects(&a, &col, None, None, None)
        .await
        .unwrap();
    assert!(unknown.objects.is_empty() && unknown.cursor.is_empty());
    let empty = c
        .list_storage_objects(&a, "", None, None, None)
        .await
        .unwrap();
    assert!(empty.objects.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_respects_version() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");
    let version = write(&c, &a, vec![object(&col, "k", "{}")]).await.remove(0);

    for wrong in ["wrong", "*"] {
        let result = c
            .delete_storage_objects(&a, vec![delete_id(&col, "k", wrong)])
            .await;
        invalid(result, DELETE_REJECTED);
    }
    assert_eq!(read(&c, &a, &col, "k", &a).await.len(), 1);
    c.delete_storage_objects(&a, vec![delete_id(&col, "k", &version)])
        .await
        .unwrap();
    assert!(read(&c, &a, &col, "k", &a).await.is_empty());
    for again in [version.as_str(), ""] {
        let result = c
            .delete_storage_objects(&a, vec![delete_id(&col, "k", again)])
            .await;
        invalid(result, DELETE_REJECTED);
    }
    let unversioned = write(&c, &a, vec![object(&col, "k2", "{}")]).await;
    assert_eq!(unversioned.len(), 1);
    c.delete_storage_objects(&a, vec![delete_id(&col, "k2", "")])
        .await
        .unwrap();
    assert!(read(&c, &a, &col, "k2", &a).await.is_empty());
}
