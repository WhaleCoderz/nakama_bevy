//! Leaderboard records (REST).

use super::Client;
use super::query::Query;
use super::refresh::{bearer_call_at, bearer_call_unit_at};
use super::request::{NO_BODY, expand_path, path_segment};
use crate::{Error, Session, api, routes};
use std::future::Future;

/// The path of a route whose only parameter is the leaderboard id.
fn leaderboard_path(template: &str, leaderboard_id: &str) -> Result<String, Error> {
    let id = path_segment("leaderboard_id", leaderboard_id)?;
    expand_path(template, &[("leaderboardId", id)])
}

impl Client {
    /// Writes the session user's record in a leaderboard and returns the
    /// stored record.
    ///
    /// `record` carries every proto field. Set `record.operator` to an
    /// [`api::Operator`] cast with `as i32`: `NoOverride` (0) uses the
    /// leaderboard's own operator, any other value overrides it for this
    /// write. `metadata` must be a JSON object, as text, or empty.
    ///
    /// `leaderboard_id` is percent-encoded into the path (a space and a `%`
    /// round-trip), but it must not contain `/` and must not be exactly `.`
    /// or `..`: those return [`Error::InvalidArgument`] without sending a
    /// request. Nakama 3.42 decodes `%2F` before routing, so even an existing
    /// `x/y` leaderboard gets 404 `NotFound` `Not Found` from the router, and
    /// the client's URL parser removes a `.` or `..` segment, which would
    /// send the request to the parent path. An id with dots (`lb.v2`) works.
    ///
    /// Pinned against Nakama 3.42, on a leaderboard whose stored score is 10
    /// (first write, 10 with `Best`):
    /// - A second write of 4 stores 10 with `Best` (`num_score` stays 1), 4
    ///   with `Set`, 14 with `Increment` and 6 with `Decrement`. A second
    ///   write of 20 stores 20 with `Best`, 20 with `Set`, 30 with
    ///   `Increment` and 0 with `Decrement` (the score does not go below 0).
    ///   Each of these raises `num_score` to 2, except a lower `Best`.
    /// - A write that leaves the stored score unchanged is not counted: a
    ///   lower or equal `Best`, an equal `Set` and an `Increment` or
    ///   `Decrement` of 0 all keep `num_score` and the stored `metadata`, and
    ///   drop the new `metadata`. An empty `metadata` keeps the stored one
    ///   (it does not clear it).
    /// - `NoOverride` follows the leaderboard's operator: a second write of 4
    ///   after 10 stores 10 on a `best` leaderboard, 4 on `set`, 14 on `incr`
    ///   and 0 on `decr`. On a `decr` leaderboard the first write stores 0,
    ///   not the score sent.
    /// - A score above 2^53 (`9_007_199_254_740_993`) reads back exactly.
    /// - An unknown leaderboard gets 404 `NotFound` `Leaderboard not found.`.
    /// - An `authoritative` leaderboard gets 403 `PermissionDenied`
    ///   `Leaderboard only allows authoritative score submissions.`.
    /// - A `metadata` that is not a JSON object gets 400 `InvalidArgument`
    ///   `Metadata value must be JSON, if provided.`: `not json`, `[1]`, `1`,
    ///   `"x"`, `null` and a blank text all get it. Leading whitespace before
    ///   the object is accepted. Valid metadata comes back
    ///   re-serialised, in the write reply and in a list: `{"k":1}` is
    ///   returned as the text `{"k": 1}` (a space after the colon).
    /// - A negative score or subscore gets 500 `Internal` `Error writing
    ///   score to leaderboard.` (the database rejects it), except with
    ///   `Decrement`, which accepts a negative score and adds its magnitude:
    ///   10 then `Decrement` of -5 stores 15. A `decr` leaderboard's first
    ///   write of -5 stores 0. A score of 0 is accepted.
    ///
    /// nakama-cpp: `writeLeaderboardRecord`.
    pub fn write_leaderboard_record(
        &self,
        session: &Session,
        leaderboard_id: &str,
        record: api::write_leaderboard_record_request::LeaderboardRecordWrite,
    ) -> impl Future<Output = Result<api::LeaderboardRecord, Error>> + Send + use<> {
        let session = session.clone();
        let path = leaderboard_path(routes::WRITE_LEADERBOARD_RECORD.path, leaderboard_id);
        self.run(move |inner| async move {
            let route = &routes::WRITE_LEADERBOARD_RECORD;
            bearer_call_at(&inner, route, &path?, &[], Some(&record), &session).await
        })
    }

    /// Lists a leaderboard's records, a page at a time.
    ///
    /// The request carries every proto field. An empty `owner_ids` and an
    /// empty `cursor` send no key, and neither does a `None`; `owner_ids`
    /// sends one key per id. `leaderboard_id` must not contain `/` and must not
    /// be `.` or `..`: see [`Client::write_leaderboard_record`].
    ///
    /// Pass the previous reply's `next_cursor` as `cursor`; an empty
    /// `next_cursor` is the last page. As observed on 3.42, records come in
    /// rank order.
    ///
    /// Pinned against Nakama 3.42:
    /// - `limit: None` returns **one** record, plus a `next_cursor` while more
    ///   remain. The server accepts 1 to 1000; `Some(0)`, `Some(1001)` and
    ///   negatives get 400 `InvalidArgument` `Invalid limit - limit must be
    ///   between 1 and 1000.`.
    /// - `owner_ids` fills `owner_records` with those owners' records (an
    ///   owner with no record, such as a fresh user, is left out; the reply is
    ///   still 200). With a `limit`, `records` is the normal page and still
    ///   includes the owners. With `limit: None` and no `cursor`, `records`
    ///   is empty; with `limit: None` and a `cursor`, `records` holds one
    ///   record (the default limit of 1 applies).
    /// - A malformed id in `owner_ids` gets 400 `InvalidArgument` `One or more
    ///   owner IDs are invalid.`, and a malformed `cursor` gets 400 `Cursor
    ///   is invalid or expired.`.
    /// - `expiry` selects the reset window. On a leaderboard with a reset
    ///   schedule, `None` and `Some(0)` list the current window; the
    ///   record's own `expiry_time` (in seconds) lists it too. On a
    ///   leaderboard with one window, one second less and `Some(1)` list no
    ///   records. A value that is not a window's expiry lists no records. A past
    ///   window's expiry lists that window's records (from the 3.42 source,
    ///   `core_leaderboard.go`: a non-zero `expiry` is used as is); that is
    ///   not pinned live, since it needs a wait for a window to roll over.
    /// - An unknown leaderboard gets 404 `NotFound` `Leaderboard not found.`.
    ///
    /// nakama-cpp: `listLeaderboardRecords`.
    pub fn list_leaderboard_records(
        &self,
        session: &Session,
        request: api::ListLeaderboardRecordsRequest,
    ) -> impl Future<Output = Result<api::LeaderboardRecordList, Error>> + Send + use<> {
        let session = session.clone();
        let path = leaderboard_path(
            routes::LIST_LEADERBOARD_RECORDS.path,
            &request.leaderboard_id,
        );
        let query = Query::new()
            .repeated("owner_ids", &request.owner_ids)
            .optional("limit", request.limit)
            .text("cursor", &request.cursor)
            .optional("expiry", request.expiry)
            .into_pairs();
        self.run(move |inner| async move {
            let route = &routes::LIST_LEADERBOARD_RECORDS;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }

    /// Lists the records around an owner's record: the owner's rank-order
    /// neighbours, with the owner's record among them.
    ///
    /// `None` sends no key. Both ids must not contain `/` and must not be
    /// `.` or `..`: see [`Client::write_leaderboard_record`]. The owner id is
    /// a user id.
    ///
    /// Pinned against Nakama 3.42, on a leaderboard of three records:
    /// - `limit: Some(3)` around the middle owner returns all three in rank
    ///   order with no cursors; `Some(1)` returns the owner alone. `None`
    ///   returns **one** record, the owner's. The server accepts 1 to 100;
    ///   `Some(0)` and `Some(101)` get 400 `InvalidArgument` `Invalid limit -
    ///   limit must be between 1 and 100.`.
    /// - With `Some(2)` the middle owner gets itself and the record below it,
    ///   and a `prev_cursor`; passing that as `cursor` returns the record
    ///   above.
    /// - An owner with no record gets 200 and an empty list.
    /// - `expiry` selects the reset window as in
    ///   [`Client::list_leaderboard_records`]: on a leaderboard with one
    ///   window, a value that is not that window's expiry lists no records.
    /// - A malformed `owner_id` gets 400 `InvalidArgument` `Invalid owner ID
    ///   provided.`. A malformed `cursor` gets 500 `Internal` `Error querying
    ///   records from leaderboard.`, not a 400.
    /// - An unknown leaderboard gets 404 `NotFound` `Leaderboard not found.`.
    ///
    /// nakama-cpp: `listLeaderboardRecordsAroundOwner`.
    pub fn list_leaderboard_records_around_owner(
        &self,
        session: &Session,
        leaderboard_id: &str,
        owner_id: &str,
        limit: Option<u32>,
        expiry: Option<i64>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::LeaderboardRecordList, Error>> + Send + use<> {
        let session = session.clone();
        let path = path_segment("leaderboard_id", leaderboard_id).and_then(|id| {
            let owner = path_segment("owner_id", owner_id)?;
            expand_path(
                routes::LIST_LEADERBOARD_RECORDS_AROUND_OWNER.path,
                &[("leaderboardId", id), ("ownerId", owner)],
            )
        });
        let query = Query::new()
            .optional("limit", limit)
            .optional("expiry", expiry)
            .optional("cursor", cursor)
            .into_pairs();
        self.run(move |inner| async move {
            let route = &routes::LIST_LEADERBOARD_RECORDS_AROUND_OWNER;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }

    /// Deletes the session user's record from a leaderboard.
    ///
    /// `leaderboard_id` must not contain `/` and must not be `.` or `..`: see
    /// [`Client::write_leaderboard_record`].
    ///
    /// Pinned against Nakama 3.42:
    /// - After a delete, [`Client::list_leaderboard_records`] leaves the
    ///   record out. Deleting again, and deleting when the user has no
    ///   record, both succeed.
    /// - An unknown leaderboard gets 404 `NotFound` `Leaderboard not found.`.
    /// - An `authoritative` leaderboard gets 403 `PermissionDenied`
    ///   `Leaderboard only allows authoritative score deletions.`.
    ///
    /// nakama-cpp: `deleteLeaderboardRecord`.
    pub fn delete_leaderboard_record(
        &self,
        session: &Session,
        leaderboard_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let path = leaderboard_path(routes::DELETE_LEADERBOARD_RECORD.path, leaderboard_id);
        self.run(move |inner| async move {
            let route = &routes::DELETE_LEADERBOARD_RECORD;
            bearer_call_unit_at(&inner, route, &path?, &[], NO_BODY, &session).await
        })
    }
}

#[cfg(test)]
mod tests {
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

    fn bearer(session: &Session) -> String {
        format!("Bearer {}", session.token())
    }

    #[tokio::test]
    async fn write_leaderboard_record_posts_the_record() {
        let reply = json!({"leaderboard_id": "lb 1", "owner_id": "u1", "score": "100"});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();
        let record = api::write_leaderboard_record_request::LeaderboardRecordWrite {
            score: 100,
            subscore: 5,
            metadata: r#"{"k":1}"#.into(),
            operator: api::Operator::Best as i32,
        };

        let stored = client(&fake)
            .write_leaderboard_record(&session, "lb 1", record)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Post);
        assert!(
            request.url.ends_with("/v2/leaderboard/lb%201"),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert_eq!(
            json_body(request),
            json!({"score": "100", "subscore": "5", "metadata": "{\"k\":1}", "operator": "BEST"})
        );
        assert_eq!(stored.score, 100);
    }

    #[tokio::test]
    async fn list_leaderboard_records_builds_path_and_query() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();
        let request = api::ListLeaderboardRecordsRequest {
            leaderboard_id: "lb 1".into(),
            owner_ids: vec!["a".into(), "b".into()],
            limit: Some(10),
            cursor: "c".into(),
            expiry: Some(0),
        };

        client(&fake)
            .list_leaderboard_records(&session, request)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Get);
        assert!(
            request.url.ends_with(
                "/v2/leaderboard/lb%201?owner_ids=a&owner_ids=b&limit=10&cursor=c&expiry=0"
            ),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert!(request.body.is_none());
    }

    #[tokio::test]
    async fn list_leaderboard_records_sends_no_key_for_the_defaults() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let request = api::ListLeaderboardRecordsRequest {
            leaderboard_id: "lb".into(),
            ..Default::default()
        };

        let list = client(&fake).list_leaderboard_records(&session(), request);
        list.await.unwrap();

        assert!(fake.requests()[0].url.ends_with("/v2/leaderboard/lb"));
    }

    #[tokio::test]
    async fn around_owner_sends_no_key_for_the_defaults() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let list = client(&fake).list_leaderboard_records_around_owner(
            &session(),
            "lb",
            "u1",
            None,
            None,
            None,
        );
        list.await.unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/leaderboard/lb/owner/u1"), "{url}");
    }

    #[tokio::test]
    async fn around_owner_encodes_both_ids() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        let list = client(&fake).list_leaderboard_records_around_owner(
            &session,
            "lb",
            "u 1",
            Some(5),
            Some(10),
            Some("c"),
        );
        list.await.unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Get);
        assert!(
            request
                .url
                .ends_with("/v2/leaderboard/lb/owner/u%201?limit=5&expiry=10&cursor=c"),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert!(request.body.is_none());
    }

    #[tokio::test]
    async fn delete_leaderboard_record_deletes() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        let delete = client(&fake).delete_leaderboard_record(&session, "lb");
        delete.await.unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Delete);
        assert!(
            request.url.ends_with("/v2/leaderboard/lb"),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert!(request.body.is_none());
    }

    #[tokio::test]
    async fn a_slash_in_an_id_is_rejected_without_a_request() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();
        let write = api::write_leaderboard_record_request::LeaderboardRecordWrite::default();
        let list = api::ListLeaderboardRecordsRequest {
            leaderboard_id: "a/b".into(),
            ..Default::default()
        };

        let results = [
            client
                .write_leaderboard_record(&session, "a/b", write)
                .await
                .map(drop),
            client
                .list_leaderboard_records(&session, list)
                .await
                .map(drop),
            client
                .list_leaderboard_records_around_owner(&session, "a/b", "u", None, None, None)
                .await
                .map(drop),
            client
                .list_leaderboard_records_around_owner(&session, "lb", "u/v", None, None, None)
                .await
                .map(drop),
            client.delete_leaderboard_record(&session, "a/b").await,
        ];

        for result in results {
            assert!(
                matches!(result, Err(Error::InvalidArgument(_))),
                "got {result:?}"
            );
        }
        assert!(fake.requests().is_empty());
    }
}
