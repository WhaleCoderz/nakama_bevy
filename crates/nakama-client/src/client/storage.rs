//! Storage objects (REST).

use super::Client;
use super::query::Query;
use super::refresh::{bearer_call, bearer_call_at, bearer_call_unit};
use super::request::{expand_path, path_segment};
use crate::{Error, Session, api, routes};
use std::future::Future;

/// Who may read a storage object. Pass `Some(value.into())` as
/// `WriteStorageObject::permission_read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoragePermissionRead {
    /// Only the server runtime can read the object.
    NoRead = 0,
    /// Only the owner can read the object.
    OwnerRead = 1,
    /// Any user can read the object.
    PublicRead = 2,
}

/// Who may write a storage object. Pass `Some(value.into())` as
/// `WriteStorageObject::permission_write`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum StoragePermissionWrite {
    /// Only the server runtime can write the object.
    NoWrite = 0,
    /// The owner can write the object.
    OwnerWrite = 1,
}

impl From<StoragePermissionRead> for i32 {
    fn from(permission: StoragePermissionRead) -> i32 {
        permission as i32
    }
}

impl From<StoragePermissionWrite> for i32 {
    fn from(permission: StoragePermissionWrite) -> i32 {
        permission as i32
    }
}

impl api::StorageObject {
    /// The read permission, or `None` for a number this client does not know.
    pub fn permission_read(&self) -> Option<StoragePermissionRead> {
        match self.permission_read {
            0 => Some(StoragePermissionRead::NoRead),
            1 => Some(StoragePermissionRead::OwnerRead),
            2 => Some(StoragePermissionRead::PublicRead),
            _ => None,
        }
    }

    /// The write permission, or `None` for a number this client does not know.
    pub fn permission_write(&self) -> Option<StoragePermissionWrite> {
        match self.permission_write {
            0 => Some(StoragePermissionWrite::NoWrite),
            1 => Some(StoragePermissionWrite::OwnerWrite),
            _ => None,
        }
    }
}

impl Client {
    /// Writes storage objects owned by the session's user, and returns one
    /// acknowledgement per object.
    ///
    /// A `WriteStorageObject` carries every proto field. `value` must be a
    /// JSON object, sent as a string. `permission_read` and
    /// `permission_write` take [`StoragePermissionRead`] and
    /// [`StoragePermissionWrite`] through `.into()`; `None` sends no key and
    /// the server stores owner read and owner write. The server keeps the
    /// value as JSONB, so a read returns it re-serialised (`{"hp":10}` comes
    /// back as `{"hp": 10}`): compare parsed JSON, not text.
    ///
    /// `version` is the optimistic-concurrency guard:
    /// - `""` overwrites whatever is stored. The version is the md5 of the
    ///   `value` text as sent (3.42 `core_storage.go`), so rewriting the same
    ///   text returns the same version, and the same JSON spaced differently
    ///   returns another.
    /// - `"*"` writes only if the object does not exist yet.
    /// - A hash writes only if it is the stored object's current version.
    ///
    /// Pinned against Nakama 3.42, each a 400 with the message given:
    /// - A stale version, `"*"` on an existing object, and any version on a
    ///   missing object get `FailedPrecondition`
    ///   `Storage write rejected - version check failed.`.
    /// - A `value` that is not a JSON object (`[1]`, `5`, `"x"`, `null`,
    ///   `not json`) gets `InvalidArgument` `Value must be a JSON object.`.
    /// - An empty `collection` or `key` gets `InvalidArgument` `Invalid
    ///   collection or key value supplied. They must be set.`.
    /// - A permission out of range gets `InvalidArgument` `Invalid Read
    ///   permission supplied. It must be either 0, 1 or 2.` or `Invalid Write
    ///   permission supplied. It must be either 0 or 1.`.
    /// - Overwriting an object whose write permission is `NoWrite` gets
    ///   `InvalidArgument` `Storage write rejected - permission denied.`.
    ///
    /// Also pinned: an empty `value`, which `..Default::default()` leaves,
    /// gets the `Invalid collection or key value supplied. They must be
    /// set.` message above, not the JSON-object one. One rejected object
    /// rolls back the whole batch, and none is stored. A key repeated in one
    /// batch is accepted with one ack per entry; the last entry is stored and
    /// the first ack's version is already stale.
    ///
    /// An empty list is accepted and returns no acks.
    ///
    /// nakama-cpp: `writeStorageObjects`.
    pub fn write_storage_objects(
        &self,
        session: &Session,
        objects: Vec<api::WriteStorageObject>,
    ) -> impl Future<Output = Result<api::StorageObjectAcks, Error>> + Send + use<> {
        let session = session.clone();
        let body = api::WriteStorageObjectsRequest { objects };
        self.run(move |inner| async move {
            let route = &routes::WRITE_STORAGE_OBJECTS;
            bearer_call(&inner, route, &[], Some(&body), &session).await
        })
    }

    /// Reads storage objects by id; an object that is missing or that the
    /// session may not read is left out of the reply, not reported as an
    /// error.
    ///
    /// Pinned against Nakama 3.42:
    /// - The owner reads its `OwnerRead` and `PublicRead` objects. Another
    ///   user reads only `PublicRead` ones. Nobody reads a `NoRead` object
    ///   through this API, its owner included.
    /// - `user_id` names the owner and must be set for a user's object: an
    ///   empty `user_id` does not mean "mine", it addresses the objects the
    ///   server runtime owns (from the 3.42 source,
    ///   `server/core_storage.go:461-470`: an empty `user_id` reads as the nil
    ///   UUID). A malformed one, and an explicit nil UUID,
    ///   get 400 `InvalidArgument` `Invalid user ID - make sure user ID is a
    ///   valid UUID.`.
    /// - Compare `value` as parsed JSON, since the server re-serialises it.
    ///
    /// nakama-cpp: `readStorageObjects`.
    pub fn read_storage_objects(
        &self,
        session: &Session,
        object_ids: Vec<api::ReadStorageObjectId>,
    ) -> impl Future<Output = Result<api::StorageObjects, Error>> + Send + use<> {
        let session = session.clone();
        let body = api::ReadStorageObjectsRequest { object_ids };
        self.run(move |inner| async move {
            let route = &routes::READ_STORAGE_OBJECTS;
            bearer_call(&inner, route, &[], Some(&body), &session).await
        })
    }

    /// Lists the objects of a collection, a page at a time.
    ///
    /// `collection` is percent-encoded into the path, but it must not
    /// contain `/` and must not be exactly `.` or `..`: those return
    /// [`Error::InvalidArgument`] without sending a request. Nakama 3.42
    /// decodes `%2F` before routing, so `x/y` would reach the user-scoped
    /// twin route `/v2/storage/{collection}/{userId}` and could silently list
    /// another collection's public objects. The client's URL parser removes
    /// a `.` or `..` segment, so `.` would silently list `/v2/storage/` and
    /// return no objects. A name with dots (`saves.v2`) works.
    ///
    /// Pass the next page's `cursor` from the previous reply; an empty reply
    /// cursor is the last page. As observed on 3.42, the server orders a
    /// list by read permission, then key, then user id; the order is not a
    /// documented guarantee.
    ///
    /// Pinned against Nakama 3.42:
    /// - `user_id: None` lists the `PublicRead` objects of every user in the
    ///   collection, server-owned ones included. `Some(id)` lists that
    ///   user's objects the session may read: the session's own `OwnerRead`
    ///   and `PublicRead` objects (a `NoRead` one is left out), only the
    ///   public ones for another user.
    /// - `limit: None` returns **one** object, not a page, and a cursor
    ///   while more remain. The server accepts 1 to 100; `Some(0)`,
    ///   `Some(101)` and negatives get 400 `InvalidArgument` `Invalid limit -
    ///   limit must be between 1 and 100.`.
    /// - A malformed `user_id` gets 400 `Invalid user ID - make sure user ID
    ///   is a valid UUID.` and a malformed `cursor` gets 400 `Malformed
    ///   cursor was used.`.
    /// - An unknown collection, and an empty `collection` (the list handler
    ///   runs with an empty name), list no objects and return 200.
    ///
    /// nakama-cpp: `listStorageObjects`, `listUsersStorageObjects`.
    pub fn list_storage_objects(
        &self,
        session: &Session,
        collection: &str,
        user_id: Option<&str>,
        limit: Option<i32>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::StorageObjectList, Error>> + Send + use<> {
        let session = session.clone();
        let path = path_segment("collection", collection).and_then(|collection| {
            expand_path(
                routes::LIST_STORAGE_OBJECTS.path,
                &[("collection", collection)],
            )
        });
        let query = Query::new()
            .optional("user_id", user_id)
            .optional("limit", limit)
            .optional("cursor", cursor)
            .into_pairs();
        self.run(move |inner| async move {
            let route = &routes::LIST_STORAGE_OBJECTS;
            bearer_call_at(
                &inner,
                route,
                &path?,
                &query,
                super::request::NO_BODY,
                &session,
            )
            .await
        })
    }

    /// Deletes storage objects owned by the session's user.
    ///
    /// `version` `""` deletes whatever is stored; a hash deletes only the
    /// object at that version.
    ///
    /// Pinned against Nakama 3.42: a wrong version, `"*"`, a missing or
    /// already deleted object, and an object whose write permission is
    /// `NoWrite` all get the same 400 `InvalidArgument` `Storage delete
    /// rejected - not found, version check failed, or permission denied.`.
    /// After a delete, [`Client::read_storage_objects`] leaves the object
    /// out.
    ///
    /// nakama-cpp: `deleteStorageObjects`.
    pub fn delete_storage_objects(
        &self,
        session: &Session,
        object_ids: Vec<api::DeleteStorageObjectId>,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let body = api::DeleteStorageObjectsRequest { object_ids };
        self.run(move |inner| async move {
            let route = &routes::DELETE_STORAGE_OBJECTS;
            bearer_call_unit(&inner, route, &[], Some(&body), &session).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{StoragePermissionRead, StoragePermissionWrite};
    use crate::api;
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use crate::{Error, Session};
    use serde_json::json;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    #[tokio::test]
    async fn write_storage_objects_puts_the_objects() {
        let reply = json!({"acks": [
            {"collection": "saves", "key": "slot1", "version": "v1", "user_id": "u1"}
        ]});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();
        let object = api::WriteStorageObject {
            collection: "saves".into(),
            key: "slot1".into(),
            value: r#"{"hp":10}"#.into(),
            permission_read: Some(StoragePermissionRead::PublicRead.into()),
            permission_write: Some(StoragePermissionWrite::OwnerWrite.into()),
            ..Default::default()
        };

        let acks = client(&fake)
            .write_storage_objects(&session, vec![object])
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Put);
        assert!(request.url.ends_with("/v2/storage"), "got {}", request.url);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(
            json_body(request),
            json!({"objects": [{
                "collection": "saves", "key": "slot1", "value": "{\"hp\":10}",
                "permission_read": 2, "permission_write": 1
            }]})
        );
        assert_eq!(acks.acks[0].version, "v1");
    }

    #[tokio::test]
    async fn read_storage_objects_posts_the_ids() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let id = api::ReadStorageObjectId {
            collection: "c".into(),
            key: "k".into(),
            user_id: "u".into(),
        };

        let session = session();

        client(&fake)
            .read_storage_objects(&session, vec![id])
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert!(request.url.ends_with("/v2/storage"), "got {}", request.url);
        assert_eq!(
            json_body(request),
            json!({"object_ids": [{"collection": "c", "key": "k", "user_id": "u"}]})
        );
    }

    #[tokio::test]
    async fn list_storage_objects_encodes_collection_and_query() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();

        let all =
            client.list_storage_objects(&session, "my saves", Some("u1"), Some(10), Some("c1"));
        all.await.unwrap();
        let none = client.list_storage_objects(&session, "my saves", None, None, None);
        none.await.unwrap();

        let requests = fake.requests();
        let expected = format!("Bearer {}", session.token());
        assert_eq!(requests[0].method, HttpMethod::Get);
        assert_eq!(
            header(&requests[0], "Authorization"),
            Some(expected.as_str())
        );
        assert!(requests[0].body.is_none());
        assert!(
            requests[0]
                .url
                .ends_with("/v2/storage/my%20saves?user_id=u1&limit=10&cursor=c1"),
            "got {}",
            requests[0].url
        );
        assert!(
            requests[1].url.ends_with("/v2/storage/my%20saves"),
            "got {}",
            requests[1].url
        );
    }

    #[tokio::test]
    async fn list_storage_objects_rejects_a_slash_in_the_collection() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let result = client(&fake)
            .list_storage_objects(&session(), "a/b", None, None, None)
            .await;

        assert!(
            matches!(result, Err(Error::InvalidArgument(_))),
            "got {result:?}"
        );
        assert!(fake.requests().is_empty());
    }

    #[tokio::test]
    async fn delete_storage_objects_puts_to_delete() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let id = api::DeleteStorageObjectId {
            collection: "c".into(),
            key: "k".into(),
            version: "v".into(),
        };

        let session = session();

        client(&fake)
            .delete_storage_objects(&session, vec![id])
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Put);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert!(
            request.url.ends_with("/v2/storage/delete"),
            "got {}",
            request.url
        );
        assert_eq!(
            json_body(request),
            json!({"object_ids": [{"collection": "c", "key": "k", "version": "v"}]})
        );
    }

    #[test]
    fn storage_permissions_convert_both_ways() {
        assert_eq!(i32::from(StoragePermissionRead::PublicRead), 2);
        assert_eq!(i32::from(StoragePermissionWrite::OwnerWrite), 1);
        let object = api::StorageObject {
            permission_read: 2,
            permission_write: 0,
            ..Default::default()
        };
        assert_eq!(
            object.permission_read(),
            Some(StoragePermissionRead::PublicRead)
        );
        assert_eq!(
            object.permission_write(),
            Some(StoragePermissionWrite::NoWrite)
        );
        let unknown = api::StorageObject {
            permission_read: 7,
            permission_write: 7,
            ..Default::default()
        };
        assert_eq!(
            (unknown.permission_read(), unknown.permission_write()),
            (None, None)
        );
    }
}
