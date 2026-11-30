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
    let stored = read(&c, &a, &collection, "slot1", &a).await;
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].version, versions[0]);
    assert_eq!(stored[0].user_id, a.user_id());
    assert_eq!(
        serde_json::from_str::<Value>(&stored[0].value).unwrap(),
        json!({"hp": 10})
    );
    let missing = read(&c, &a, &collection, "other", &a).await;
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
    let same = write(&c, &a, vec![object(&col, "k", r#"{"n":3}"#)]).await;
    assert_eq!(same[0], overwrite[0], "the version follows the value text");
    let spaced = write(&c, &a, vec![object(&col, "k", r#"{"n": 3}"#)]).await;
    assert_ne!(spaced[0], same[0]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn write_checks_values_names_and_empty_batches() {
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

/// An object with the given permissions.
fn permitted(
    collection: &str,
    key: &str,
    read: StoragePermissionRead,
    write: StoragePermissionWrite,
) -> WriteStorageObject {
    with_permissions(object(collection, key, "{}"), read, write)
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn a_batch_is_all_or_nothing_and_repeated_keys_keep_the_last() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");

    let empty = c
        .write_storage_objects(&a, vec![object(&col, "k", "")])
        .await;
    invalid(empty, BAD_NAME);
    let batch = vec![object(&col, "good", "{}"), object(&col, "bad", "[1]")];
    invalid(c.write_storage_objects(&a, batch).await, NOT_OBJECT);
    assert!(read(&c, &a, &col, "good", &a).await.is_empty());

    let twice = vec![
        object(&col, "k", r#"{"n":1}"#),
        object(&col, "k", r#"{"n":2}"#),
    ];
    let versions = write(&c, &a, twice).await;
    assert_eq!(versions.len(), 2);
    let stored = read(&c, &a, &col, "k", &a).await;
    assert_eq!(
        serde_json::from_str::<Value>(&stored[0].value).unwrap(),
        json!({"n": 2})
    );
    assert_eq!(stored[0].version, versions[1]);
    let stale = with_version(object(&col, "k", "{}"), &versions[0]);
    let result = c.write_storage_objects(&a, vec![stale]).await;
    assert_api_error_message(result, 400, GrpcCode::FailedPrecondition, STALE);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn permissions_control_other_readers() {
    use StoragePermissionRead::{NoRead, OwnerRead, PublicRead};
    use StoragePermissionWrite::OwnerWrite;
    let c = client();
    let (a, b) = (device_session(&c).await, device_session(&c).await);
    let col = unique("saves");
    let public = with_permissions(object(&col, "pub", r#"{"a":1}"#), PublicRead, OwnerWrite);
    let objects = vec![
        public,
        permitted(&col, "own", OwnerRead, OwnerWrite),
        permitted(&col, "none", NoRead, OwnerWrite),
        object(&col, "default", "{}"),
    ];
    write(&c, &a, objects).await;

    let seen = read(&c, &b, &col, "pub", &a).await;
    assert_eq!(seen[0].permission_read(), Some(PublicRead));
    assert_eq!(seen[0].permission_write(), Some(OwnerWrite));
    for key in ["own", "none", "default"] {
        assert!(read(&c, &b, &col, key, &a).await.is_empty(), "{key}");
    }
    assert!(read(&c, &a, &col, "none", &a).await.is_empty());
    let own = read(&c, &a, &col, "default", &a).await;
    assert_eq!(own[0].permission_read(), Some(OwnerRead));
    assert_eq!(own[0].permission_write(), Some(OwnerWrite));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn read_and_write_reject_bad_owners_and_permissions() {
    let c = client();
    let a = device_session(&c).await;
    let col = unique("saves");
    let public = StoragePermissionRead::PublicRead;
    write(
        &c,
        &a,
        vec![permitted(
            &col,
            "pub",
            public,
            StoragePermissionWrite::OwnerWrite,
        )],
    )
    .await;

    let no_owner = ReadStorageObjectId {
        user_id: String::new(),
        ..id(&col, "pub", &a)
    };
    let found = c.read_storage_objects(&a, vec![no_owner]).await.unwrap();
    assert!(found.objects.is_empty());
    let bad_owner = ReadStorageObjectId {
        user_id: "zz".to_owned(),
        ..id(&col, "pub", &a)
    };
    invalid(c.read_storage_objects(&a, vec![bad_owner]).await, BAD_USER);
    let nil_owner = ReadStorageObjectId {
        user_id: "00000000-0000-0000-0000-000000000000".to_owned(),
        ..id(&col, "pub", &a)
    };
    invalid(c.read_storage_objects(&a, vec![nil_owner]).await, BAD_USER);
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

/// The most pages a paging loop may fetch before the test fails.
const MAX_PAGES: usize = 10;

/// Two users and a collection: `a` has public `a`, `b`, `c`, owner-only
/// `private` and unreadable `hidden`; `b` has public `bpub`.
async fn seeded() -> (Client, Session, Session, String) {
    let c = client();
    let (a, b) = (device_session(&c).await, device_session(&c).await);
    let col = unique("saves");
    let public = |key: &str| {
        let write = StoragePermissionWrite::OwnerWrite;
        permitted(&col, key, StoragePermissionRead::PublicRead, write)
    };
    let mine = vec![
        public("a"),
        public("b"),
        public("c"),
        object(&col, "private", "{}"),
        permitted(
            &col,
            "hidden",
            StoragePermissionRead::NoRead,
            StoragePermissionWrite::OwnerWrite,
        ),
    ];
    write(&c, &a, mine).await;
    write(&c, &b, vec![public("bpub")]).await;
    (c, a, b, col)
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_pages_every_object_once() {
    let (c, a, _b, col) = seeded().await;

    let mut seen = Vec::new();
    let mut cursor = String::new();
    for _ in 0..MAX_PAGES {
        let after = (!cursor.is_empty()).then_some(cursor.as_str());
        let page = c.list_storage_objects(&a, &col, None, Some(1), after).await;
        let page = page.unwrap();
        assert_eq!(page.objects.len(), 1);
        seen.extend(keys(&page).into_iter().map(str::to_owned));
        cursor = page.cursor;
        if cursor.is_empty() {
            break;
        }
    }
    assert!(
        cursor.is_empty(),
        "the cursor never ran out in {MAX_PAGES} pages"
    );
    seen.sort_unstable();
    assert_eq!(seen, ["a", "b", "bpub", "c"]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_scopes_objects_by_limit_and_user_id() {
    let (c, a, b, col) = seeded().await;

    let default = c.list_storage_objects(&a, &col, None, None, None).await;
    let default = default.unwrap();
    assert_eq!(default.objects.len(), 1, "the default limit is one");
    assert!(["a", "b", "bpub", "c"].contains(&default.objects[0].key.as_str()));
    assert!(!default.cursor.is_empty());
    let a_id = a.user_id();
    let mine = c.list_storage_objects(&a, &col, Some(&a_id), Some(100), None);
    assert_eq!(keys(&mine.await.unwrap()), ["a", "b", "c", "private"]);
    let theirs = c.list_storage_objects(&b, &col, Some(&a_id), Some(100), None);
    assert_eq!(keys(&theirs.await.unwrap()), ["a", "b", "c"]);
    let others = c.list_storage_objects(&a, &col, Some(&b.user_id()), None, None);
    assert_eq!(keys(&others.await.unwrap()), ["bpub"]);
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
async fn list_rejects_a_slash_in_the_collection() {
    let c = client();
    let a = device_session(&c).await;
    let twin = format!("{}/{}", unique("saves"), a.user_id());

    for collection in ["x/y", twin.as_str(), "/", "x/"] {
        let result = c
            .list_storage_objects(&a, collection, None, None, None)
            .await;
        assert!(
            matches!(result, Err(nakama_client::Error::InvalidArgument(_))),
            "{collection}: {result:?}"
        );
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_rejects_a_dot_segment_collection() {
    let c = client();
    let a = device_session(&c).await;

    for collection in [".", ".."] {
        let result = c
            .list_storage_objects(&a, collection, None, None, None)
            .await;
        assert!(
            matches!(result, Err(nakama_client::Error::InvalidArgument(_))),
            "{collection}: {result:?}"
        );
    }
    let dotted = format!("{}.v2", unique("saves"));
    let page = c.list_storage_objects(&a, &dotted, None, Some(1), None);
    assert!(page.await.unwrap().objects.is_empty());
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
