//! Tournaments (REST).

use super::Client;
use super::query::Query;
use super::refresh::{bearer_call_at, bearer_call_unit_at};
use super::request::{NO_BODY, expand_path, path_segment};
use crate::{Error, Session, api, routes};
use std::future::Future;

/// The path of a route whose only parameter is the tournament id.
fn tournament_path(template: &str, tournament_id: &str) -> Result<String, Error> {
    let id = path_segment("tournament_id", tournament_id)?;
    expand_path(template, &[("tournamentId", id)])
}

impl Client {
    /// Joins a tournament as the session user.
    ///
    /// `tournament_id` is percent-encoded into the path, but it must not
    /// contain `/` and must not be exactly `.` or `..`: those return
    /// [`Error::InvalidArgument`] without sending a request. Nakama 3.42
    /// decodes `%2F` before routing, so a request for `/v2/tournament/a%2Fb`
    /// gets 404 `NotFound` `Not Found` from the router.
    ///
    /// Pinned against Nakama 3.42:
    /// - A tournament with `join_required` refuses a write before the join:
    ///   [`Client::write_tournament_record`] gets 400 `FailedPrecondition`
    ///   `Must join tournament before attempting to write value.`. A second
    ///   join succeeds, adds nothing to the tournament's `size` (on a
    ///   tournament with a `max_size`) and keeps the user's record. A
    ///   tournament without `join_required` takes a write with no join, and
    ///   a later join succeeds.
    /// - A tournament that has not started yet can be joined.
    /// - An unknown tournament gets 404 `NotFound` `Tournament not found.`.
    /// - A tournament with `join_required` that has ended gets 400
    ///   `InvalidArgument` `Tournament is not active and cannot accept new
    ///   joins.`.
    /// - Once `max_size` users have joined, another user gets 400
    ///   `InvalidArgument` `Tournament cannot be joined as it has reached its
    ///   max size.`.
    ///
    /// nakama-cpp: `joinTournament`.
    pub fn join_tournament(
        &self,
        session: &Session,
        tournament_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let path = tournament_path(routes::JOIN_TOURNAMENT.path, tournament_id);
        self.run(move |inner| async move {
            let route = &routes::JOIN_TOURNAMENT;
            bearer_call_unit_at(&inner, route, &path?, &[], NO_BODY, &session).await
        })
    }

    /// Lists tournaments, a page at a time.
    ///
    /// The request carries every proto field; a `None` and an empty `cursor`
    /// send no key. Pass the reply's `cursor` as the next request's `cursor`;
    /// an empty `cursor` is the last page. The order of the tournaments is
    /// not pinned.
    ///
    /// Pinned against Nakama 3.42:
    /// - With no time filter the list holds the tournaments that are active
    ///   and those that have not started yet, and leaves out the ones that
    ///   have ended.
    /// - `category_start` and `category_end` both include their value:
    ///   `20` to `20` lists the tournaments of category 20. Categories run
    ///   from 0 to 127 (the test server's create RPC, which calls Nakama's
    ///   `TournamentCreate`, answers 500 `failed to create tournament:
    ///   category must be 0-127` for 128 and for -1). A `category_end` of 128
    ///   or more gets 400 `InvalidArgument` with the message `Tournament
    ///   category end must be >=0 and <128.`, and one below `category_start`
    ///   gets 400 `InvalidArgument` `Tournament category end must be greater
    ///   than category start.`.
    /// - An `end_time` below `start_time` gets 400 `InvalidArgument`
    ///   `Tournament end time must be greater than start time.`.
    /// - `start_time` (Unix seconds): a value a day ahead leaves out a
    ///   tournament that started just now and keeps one starting in 30 days.
    /// - `end_time` (Unix seconds): a value 90 days ahead lists a tournament
    ///   ending in 60 days and one that ended long ago, and leaves out one
    ///   with no end time. `Some(0)` lists the tournament with no end time and
    ///   leaves out the others.
    /// - The server accepts a `limit` of 1 to 100; `Some(0)`, negatives,
    ///   `Some(101)` and `Some(1000)` get 400 `InvalidArgument` `Limit must be
    ///   between 1 and 100.`. `limit: None` means 100 (from the 3.42 source,
    ///   `server/api_tournament.go`); a test's three tournaments came back in
    ///   one page.
    /// - The general filter rules are from the 3.42 source
    ///   (`server/leaderboard_cache.go`): a tournament is listed when it
    ///   starts at or after `start_time`; `end_time` 0 means no end time;
    ///   without an `end_time`, ended tournaments are left out, and with one
    ///   the tournaments that end by it are listed, ended ones included.
    /// - A malformed `cursor` gets 500 `Unknown` `leaderboard cursor
    ///   invalid`, not a 400.
    /// - A tournament created with no `max_size` has `size` 0, however many
    ///   users joined or wrote, and `max_size` reads 2147483647.
    ///
    /// nakama-cpp: `listTournaments`.
    pub fn list_tournaments(
        &self,
        session: &Session,
        request: api::ListTournamentsRequest,
    ) -> impl Future<Output = Result<api::TournamentList, Error>> + Send + use<> {
        let session = session.clone();
        let query = Query::new()
            .optional("category_start", request.category_start)
            .optional("category_end", request.category_end)
            .optional("start_time", request.start_time)
            .optional("end_time", request.end_time)
            .optional("limit", request.limit)
            .text("cursor", &request.cursor)
            .into_pairs();
        self.run(move |inner| async move {
            let route = &routes::LIST_TOURNAMENTS;
            bearer_call_at(&inner, route, route.path, &query, NO_BODY, &session).await
        })
    }

    /// Writes the session user's record in a tournament and returns the
    /// stored record.
    ///
    /// `record` carries every proto field. Set `record.operator` to an
    /// [`api::Operator`] cast with `as i32`: `NoOverride` (0) uses the
    /// tournament's own operator, any other value overrides it for this
    /// write. `metadata` must be a JSON object, as text, or empty.
    /// `tournament_id` must not contain `/` and must not be `.` or `..`: see
    /// [`Client::join_tournament`]. The write is a `PUT`.
    ///
    /// Pinned against Nakama 3.42, on a tournament whose first write stored
    /// 10 with `Best`:
    /// - A second write of 4 stores 10 with `Best`, 4 with `Set`, 14 with
    ///   `Increment` and 6 with `Decrement`. A second write of 20 stores 20
    ///   with `Best`, 20 with `Set`, 30 with `Increment` and 0 with
    ///   `Decrement`. Each raises `num_score` to 2.
    /// - `NoOverride` follows the tournament's operator: 10 then 4 stores 10
    ///   on a `best` tournament, 4 on `set`, 14 on `incr` and 0 on `decr`
    ///   (whose first write stores 0, not the score sent).
    /// - Unlike a leaderboard, every write counts: one that leaves the score
    ///   unchanged (a lower `Best`, an equal `Set`, an `Increment` or
    ///   `Decrement` of 0) still raises `num_score` and replaces the stored
    ///   `metadata`. An empty `metadata` keeps the stored one.
    /// - A score above 2^53 (`9_007_199_254_740_993`) reads back exactly. With
    ///   `Best`, a higher `subscore` wins (7, then 9) and a lower one is
    ///   ignored (3 after 9).
    /// - A `metadata` that is not a JSON object gets 400 `InvalidArgument`
    ///   `Metadata value must be JSON, if provided.`: `not json`, `[1]`, `1`,
    ///   `"x"` and `null` all get it. Leading whitespace before the object is
    ///   accepted. Valid metadata comes back re-serialised: `{"a":1}` is
    ///   returned as the text `{"a": 1}`, in the write reply and in a list.
    /// - A join stores a record with score 0, and on a tournament with
    ///   `join_required` a write updates that record. So a first write there
    ///   is not the score sent: -5 with `Best` stores 0, -5 with `Decrement`
    ///   stores 5, -5 with `Set` or `Increment` gets 500 `Internal` `Error
    ///   writing score to tournament.`, and a negative `subscore` is stored as
    ///   0. On a stored 15, -5 with `Best` keeps 15 and -5 with `Increment`
    ///   stores 10. A later `Set` of -50 gets the 500.
    /// - Without `join_required` the first write inserts the score sent: -5
    ///   with `Best` gets the 500, -5 with `Decrement` stores 0, and a
    ///   `subscore` of -1 gets the 500.
    /// - On an ascending tournament (`sort_order` asc) with `join_required`,
    ///   `Best` never stores a positive score, because the joined 0 is the
    ///   lowest: 10 then 5 both store 0 (`num_score` 1, then 2).
    /// - Without `join_required`, a user's first write takes a seat. On a
    ///   tournament that already holds `max_size` users it gets 400
    ///   `FailedPrecondition` `Tournament has reached max size.`.
    /// - A tournament with `join_required` needs [`Client::join_tournament`]
    ///   first (see there).
    /// - A tournament that has not started gets 400 `FailedPrecondition`
    ///   `Tournament is not active and cannot accept new scores.`. One that
    ///   has ended gets 404 `NotFound` `Tournament not found or has ended.`.
    /// - Past `max_num_score` the answer depends on `join_required`. Without
    ///   it, the write gets 400 `FailedPrecondition` `Reached allowed max
    ///   number of score attempts.`. With it (and the user joined), the write
    ///   succeeds but changes nothing: the reply is the stored record, with
    ///   its old score and `num_score` at the maximum.
    /// - An unknown tournament gets 404 `NotFound` `Tournament not found.`.
    /// - An `authoritative` tournament gets 403 `PermissionDenied`
    ///   `Tournament only allows authoritative score submissions.`.
    ///
    /// nakama-cpp: `writeTournamentRecord`.
    pub fn write_tournament_record(
        &self,
        session: &Session,
        tournament_id: &str,
        record: api::write_tournament_record_request::TournamentRecordWrite,
    ) -> impl Future<Output = Result<api::LeaderboardRecord, Error>> + Send + use<> {
        let session = session.clone();
        let path = tournament_path(routes::WRITE_TOURNAMENT_RECORD.path, tournament_id);
        self.run(move |inner| async move {
            let route = &routes::WRITE_TOURNAMENT_RECORD;
            bearer_call_at(&inner, route, &path?, &[], Some(&record), &session).await
        })
    }

    /// Lists a tournament's records, a page at a time.
    ///
    /// The request carries every proto field. An empty `owner_ids` and an
    /// empty `cursor` send no key, and neither does a `None`; `owner_ids`
    /// sends one key per id. `tournament_id` must not contain `/` and must not
    /// be `.` or `..`: see [`Client::join_tournament`].
    ///
    /// Pass the previous reply's `next_cursor` as `cursor`; an empty
    /// `next_cursor` is the last page. Records come in rank order (best score
    /// first, for the default sort order).
    ///
    /// Pinned against Nakama 3.42, on a tournament of three records unless a
    /// bullet says otherwise:
    /// - The server accepts a `limit` of 1 to 100; `Some(0)`, negatives,
    ///   `Some(101)`, `Some(1000)` and `Some(1001)` get 400 `InvalidArgument`
    ///   `Invalid limit - limit must be between 1 and 100.`. `rank_count` was
    ///   3.
    /// - `limit: None` means 10, not one as on a leaderboard: on a tournament
    ///   of 12 records it returns the best 10 and a `next_cursor`, while
    ///   `Some(100)` returns all 12. With `owner_ids` and a `cursor` both
    ///   sent and no `limit`, `records` comes back empty (the owners still
    ///   fill `owner_records`); with `owner_ids` and no `cursor` it holds the
    ///   10.
    /// - `owner_ids` fills `owner_records` with those owners' records (an
    ///   owner with no record is left out; the reply is still 200). With a
    ///   `limit`, `records` is the normal page and still includes the owners.
    /// - A malformed id in `owner_ids` gets 400 `InvalidArgument` `One or more
    ///   owner IDs are invalid.`, and a malformed `cursor` gets 400
    ///   `InvalidArgument` `Cursor is invalid or expired.`.
    /// - `expiry` on a tournament with no reset schedule, whose records have
    ///   no `expiry_time`: `None` and `Some(0)` list the records, and
    ///   `Some(1)` and `Some(2_000_000_000)` list none. A tournament with a
    ///   reset schedule is not pinned live, since it needs a wait for a window
    ///   to roll over.
    /// - An unknown tournament gets 404 `NotFound` `Tournament not found.`,
    ///   and one that has ended gets 404 `NotFound` `Tournament has ended.`.
    ///
    /// nakama-cpp: `listTournamentRecords`.
    pub fn list_tournament_records(
        &self,
        session: &Session,
        request: api::ListTournamentRecordsRequest,
    ) -> impl Future<Output = Result<api::TournamentRecordList, Error>> + Send + use<> {
        let session = session.clone();
        let path = tournament_path(routes::LIST_TOURNAMENT_RECORDS.path, &request.tournament_id);
        let query = Query::new()
            .repeated("owner_ids", &request.owner_ids)
            .optional("limit", request.limit)
            .text("cursor", &request.cursor)
            .optional("expiry", request.expiry)
            .into_pairs();
        self.run(move |inner| async move {
            let route = &routes::LIST_TOURNAMENT_RECORDS;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }

    /// Lists the records around an owner's record: the owner's rank-order
    /// neighbours, with the owner's record among them.
    ///
    /// `None` sends no key. Both ids must not contain `/` and must not be
    /// `.` or `..`: see [`Client::join_tournament`]. The owner id is a user id.
    ///
    /// Pinned against Nakama 3.42, on a tournament of three records:
    /// - `limit: Some(3)` around the middle owner returns all three in rank
    ///   order with no cursors; `Some(1)` returns the owner alone. `None`
    ///   means 100 (from the 3.42 source, `server/api_tournament.go`; a
    ///   tournament of three records returned all three). The server accepts
    ///   1 to 100; `Some(0)` and `Some(101)` get 400 `InvalidArgument` `Invalid
    ///   limit - limit must be between 1 and 100.`.
    /// - With `Some(2)` the middle owner gets itself and the record below it,
    ///   and a `prev_cursor`; passing that as `cursor` returns the record
    ///   above.
    /// - An owner with no record gets 200 and an empty list.
    /// - `expiry` selects the window as in [`Client::list_tournament_records`]:
    ///   on a tournament with no reset schedule `None` and `Some(0)` list the
    ///   records and `Some(1)` and `Some(2_000_000_000)` list none.
    /// - A malformed `owner_id` gets 400 `InvalidArgument` `Invalid owner ID
    ///   provided.`. A malformed `cursor` gets 500 `Internal` `Error querying
    ///   records from leaderboard.`, not a 400.
    /// - An unknown tournament gets 404 `NotFound` `Tournament not found.`.
    ///
    /// nakama-cpp: `listTournamentRecordsAroundOwner`.
    pub fn list_tournament_records_around_owner(
        &self,
        session: &Session,
        tournament_id: &str,
        owner_id: &str,
        limit: Option<u32>,
        expiry: Option<i64>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::TournamentRecordList, Error>> + Send + use<> {
        let session = session.clone();
        let path = path_segment("tournament_id", tournament_id).and_then(|id| {
            let owner = path_segment("owner_id", owner_id)?;
            expand_path(
                routes::LIST_TOURNAMENT_RECORDS_AROUND_OWNER.path,
                &[("tournamentId", id), ("ownerId", owner)],
            )
        });
        let query = Query::new()
            .optional("limit", limit)
            .optional("expiry", expiry)
            .optional("cursor", cursor)
            .into_pairs();
        self.run(move |inner| async move {
            let route = &routes::LIST_TOURNAMENT_RECORDS_AROUND_OWNER;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }

    /// Deletes the session user's record from a tournament.
    ///
    /// `tournament_id` must not contain `/` and must not be `.` or `..`: see
    /// [`Client::join_tournament`].
    ///
    /// Pinned against Nakama 3.42:
    /// - After a delete, [`Client::list_tournament_records`] leaves the record
    ///   out, and (on a tournament with a `max_size`) the tournament's `size`
    ///   drops by one: the delete removes the user's join too. A tournament
    ///   with `join_required` then refuses the user's next write with 400
    ///   `FailedPrecondition` `Must join tournament before attempting to
    ///   write value.` until the user joins again, and the write after that
    ///   starts from `num_score` 1.
    /// - Deleting again, and deleting when the user has no record, both
    ///   succeed.
    /// - An unknown tournament gets 500 `Internal` `Error deleting score from
    ///   tournament.`, not a 404. An `authoritative` tournament gets the same
    ///   500, not a 403.
    ///
    /// nakama-cpp has no counterpart.
    pub fn delete_tournament_record(
        &self,
        session: &Session,
        tournament_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let path = tournament_path(routes::DELETE_TOURNAMENT_RECORD.path, tournament_id);
        self.run(move |inner| async move {
            let route = &routes::DELETE_TOURNAMENT_RECORD;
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
    async fn join_tournament_posts_to_join() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        let join = client(&fake).join_tournament(&session, "t 1");
        join.await.unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Post);
        assert!(
            request.url.ends_with("/v2/tournament/t%201/join"),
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
    async fn list_tournaments_sends_every_filter() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();
        let request = api::ListTournamentsRequest {
            category_start: Some(1),
            category_end: Some(10),
            start_time: Some(0),
            end_time: Some(2_000_000_000),
            limit: Some(5),
            cursor: "c".into(),
        };

        client(&fake)
            .list_tournaments(&session, request)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Get);
        assert!(
            request.url.ends_with(
                "/v2/tournament?category_start=1&category_end=10&start_time=0\
                 &end_time=2000000000&limit=5&cursor=c"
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
    async fn list_tournaments_sends_no_key_for_the_defaults() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let list = client(&fake).list_tournaments(&session(), Default::default());
        list.await.unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/tournament"), "{url}");
    }

    #[tokio::test]
    async fn write_tournament_record_puts() {
        let reply = json!({"leaderboard_id": "t1", "owner_id": "u1", "score": "7"});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();
        let record = api::write_tournament_record_request::TournamentRecordWrite {
            score: 7,
            operator: api::Operator::Increment as i32,
            ..Default::default()
        };

        let stored = client(&fake)
            .write_tournament_record(&session, "t1", record)
            .await
            .unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Put);
        assert!(
            request.url.ends_with("/v2/tournament/t1"),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert_eq!(
            json_body(request),
            json!({"score": "7", "operator": "INCREMENT"})
        );
        assert_eq!(stored.score, 7);
    }

    #[tokio::test]
    async fn tournament_record_lists_and_delete_use_their_routes() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();
        let list = api::ListTournamentRecordsRequest {
            tournament_id: "t1".into(),
            owner_ids: vec!["a".into()],
            limit: Some(2),
            cursor: "c".into(),
            expiry: Some(10),
        };

        client
            .list_tournament_records(&session, list)
            .await
            .unwrap();
        let around =
            client.list_tournament_records_around_owner(&session, "t1", "u1", Some(3), None, None);
        around.await.unwrap();
        client
            .delete_tournament_record(&session, "t1")
            .await
            .unwrap();

        let requests = fake.requests();
        let expected = [
            (
                HttpMethod::Get,
                "/v2/tournament/t1?owner_ids=a&limit=2&cursor=c&expiry=10",
            ),
            (HttpMethod::Get, "/v2/tournament/t1/owner/u1?limit=3"),
            (HttpMethod::Delete, "/v2/tournament/t1"),
        ];
        for (request, (method, suffix)) in requests.iter().zip(expected) {
            assert_eq!(request.method, method);
            assert!(request.url.ends_with(suffix), "{}", request.url);
            assert_eq!(
                header(request, "Authorization"),
                Some(bearer(&session).as_str())
            );
            assert!(request.body.is_none());
        }
        assert_eq!(requests.len(), 3);
    }

    #[tokio::test]
    async fn the_list_around_owner_query_keys_are_in_proto_order() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let around = client(&fake).list_tournament_records_around_owner(
            &session(),
            "t1",
            "u 1",
            Some(5),
            Some(10),
            Some("c"),
        );
        around.await.unwrap();

        let url = &fake.requests()[0].url;
        assert!(
            url.ends_with("/v2/tournament/t1/owner/u%201?limit=5&expiry=10&cursor=c"),
            "{url}"
        );
    }

    #[tokio::test]
    async fn a_bad_path_id_is_rejected_without_a_request() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();
        let write = api::write_tournament_record_request::TournamentRecordWrite::default();
        let list = api::ListTournamentRecordsRequest {
            tournament_id: "a/b".into(),
            ..Default::default()
        };

        let results = [
            client.join_tournament(&session, "a/b").await,
            client.join_tournament(&session, "..").await,
            client
                .write_tournament_record(&session, ".", write)
                .await
                .map(drop),
            client
                .list_tournament_records(&session, list)
                .await
                .map(drop),
            client
                .list_tournament_records_around_owner(&session, "a/b", "u", None, None, None)
                .await
                .map(drop),
            client
                .list_tournament_records_around_owner(&session, "t", "u/v", None, None, None)
                .await
                .map(drop),
            client
                .list_tournament_records_around_owner(&session, "t", "..", None, None, None)
                .await
                .map(drop),
            client.delete_tournament_record(&session, "a/b").await,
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
