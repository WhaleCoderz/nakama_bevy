//! Leaderboard records against a live Nakama server; run with
//! `cargo xtask itest`.

mod common;

use common::{assert_api_error_message, client, create_leaderboard, device_session, unique};
use nakama_client::api::write_leaderboard_record_request::LeaderboardRecordWrite;
use nakama_client::api::{
    LeaderboardRecord, LeaderboardRecordList, ListLeaderboardRecordsRequest, Operator,
};
use nakama_client::transport::{HttpMethod, HttpRequest, HttpTransport, ReqwestTransport};
use nakama_client::{Client, Error, GrpcCode, Session};
use serde_json::json;
use std::time::Duration;

const NOT_FOUND: &str = "Leaderboard not found.";
const AUTH_WRITE: &str = "Leaderboard only allows authoritative score submissions.";
const AUTH_DELETE: &str = "Leaderboard only allows authoritative score deletions.";
const LIST_LIMIT: &str = "Invalid limit - limit must be between 1 and 1000.";
const AROUND_LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";
const BAD_OWNERS: &str = "One or more owner IDs are invalid.";
const BAD_OWNER: &str = "Invalid owner ID provided.";
const BAD_CURSOR: &str = "Cursor is invalid or expired.";
const AROUND_CURSOR: &str = "Error querying records from leaderboard.";
const BAD_METADATA: &str = "Metadata value must be JSON, if provided.";
const WRITE_FAILED: &str = "Error writing score to leaderboard.";

fn record(score: i64, operator: Operator) -> LeaderboardRecordWrite {
    LeaderboardRecordWrite {
        score,
        operator: operator as i32,
        ..Default::default()
    }
}

async fn board(c: &Client, s: &Session, settings: serde_json::Value) -> String {
    let mut settings = settings;
    settings["id"] = json!(unique("lb"));
    create_leaderboard(c, s, settings).await
}

async fn write(c: &Client, s: &Session, id: &str, score: i64, op: Operator) -> LeaderboardRecord {
    let stored = c.write_leaderboard_record(s, id, record(score, op)).await;
    stored.unwrap()
}

fn request(id: &str, limit: Option<i32>) -> ListLeaderboardRecordsRequest {
    ListLeaderboardRecordsRequest {
        leaderboard_id: id.to_owned(),
        limit,
        ..Default::default()
    }
}

async fn list(
    c: &Client,
    s: &Session,
    request: ListLeaderboardRecordsRequest,
) -> LeaderboardRecordList {
    c.list_leaderboard_records(s, request).await.unwrap()
}

async fn around(
    c: &Client,
    s: &Session,
    id: &str,
    owner: &Session,
    limit: Option<u32>,
) -> LeaderboardRecordList {
    let page = c.list_leaderboard_records_around_owner(s, id, &owner.user_id(), limit, None, None);
    page.await.unwrap()
}

fn scores(list: &LeaderboardRecordList) -> Vec<i64> {
    scores_of(&list.records)
}

fn owners(records: &[LeaderboardRecord]) -> Vec<String> {
    records
        .iter()
        .map(|record| record.owner_id.clone())
        .collect()
}

/// A leaderboard with three users at scores 30, 20 and 10 (best, descending).
struct Board {
    id: String,
    top: Session,
    mid: Session,
    low: Session,
}

async fn three(c: &Client) -> Board {
    let top = device_session(c).await;
    let id = board(c, &top, json!({})).await;
    let mid = device_session(c).await;
    let low = device_session(c).await;
    for (user, score) in [(&top, 30), (&mid, 20), (&low, 10)] {
        write(c, user, &id, score, Operator::Best).await;
    }
    Board { id, top, mid, low }
}

/// First write 10 with BEST on a `best` leaderboard, then a second write.
async fn second_write(c: &Client, s: &Session, op: Operator, score: i64) -> (i64, i32) {
    let id = board(c, s, json!({"operator": "best"})).await;
    write(c, s, &id, 10, Operator::Best).await;
    let stored = write(c, s, &id, score, op).await;
    (stored.score, stored.num_score)
}

async fn override_cases(c: &Client, s: &Session) {
    let cases = [
        (Operator::Best, 4, (10, 1)),
        (Operator::Best, 20, (20, 2)),
        (Operator::Set, 4, (4, 2)),
        (Operator::Set, 20, (20, 2)),
        (Operator::Increment, 4, (14, 2)),
        (Operator::Increment, 20, (30, 2)),
        (Operator::Decrement, 4, (6, 2)),
        (Operator::Decrement, 20, (0, 2)),
    ];
    for (op, score, expected) in cases {
        assert_eq!(
            second_write(c, s, op, score).await,
            expected,
            "{op:?} {score}"
        );
    }
}

async fn no_override_cases(c: &Client, s: &Session) {
    let cases = [
        ("best", (10, 1), (10, 1)),
        ("set", (10, 1), (4, 2)),
        ("incr", (10, 1), (14, 2)),
        ("decr", (0, 1), (0, 2)),
    ];
    for (operator, first, second) in cases {
        let id = board(c, s, json!({"operator": operator})).await;
        let one = write(c, s, &id, 10, Operator::NoOverride).await;
        let two = write(c, s, &id, 4, Operator::NoOverride).await;
        assert_eq!((one.score, one.num_score), first, "{operator} first");
        assert_eq!((two.score, two.num_score), second, "{operator} second");
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn operators_change_the_second_write() {
    let c = client();
    let s = device_session(&c).await;

    override_cases(&c, &s).await;
    no_override_cases(&c, &s).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn big_scores_survive() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;
    let big = 9_007_199_254_740_993;

    let stored = write(&c, &s, &id, big, Operator::Best).await;

    assert_eq!(stored.score, big);
    assert_eq!(scores(&list(&c, &s, request(&id, Some(10))).await), [big]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unknown_and_authoritative_are_rejected() {
    let c = client();
    let s = device_session(&c).await;
    let unknown = unique("missing");
    let locked = board(&c, &s, json!({"authoritative": true})).await;

    let write_unknown = c.write_leaderboard_record(&s, &unknown, record(1, Operator::Best));
    assert_api_error_message(write_unknown.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let list_unknown = c.list_leaderboard_records(&s, request(&unknown, None));
    assert_api_error_message(list_unknown.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let around_unknown =
        c.list_leaderboard_records_around_owner(&s, &unknown, &s.user_id(), None, None, None);
    assert_api_error_message(around_unknown.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let delete_unknown = c.delete_leaderboard_record(&s, &unknown);
    assert_api_error_message(delete_unknown.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let write_locked = c.write_leaderboard_record(&s, &locked, record(1, Operator::Best));
    assert_api_error_message(
        write_locked.await,
        403,
        GrpcCode::PermissionDenied,
        AUTH_WRITE,
    );
    let delete_locked = c.delete_leaderboard_record(&s, &locked);
    assert_api_error_message(
        delete_locked.await,
        403,
        GrpcCode::PermissionDenied,
        AUTH_DELETE,
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn bad_record_values_are_rejected() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;
    let bad_metadata = LeaderboardRecordWrite {
        metadata: "not json".to_owned(),
        ..record(1, Operator::Best)
    };

    let metadata = c.write_leaderboard_record(&s, &id, bad_metadata).await;
    assert_api_error_message(metadata, 400, GrpcCode::InvalidArgument, BAD_METADATA);
    let negative = c.write_leaderboard_record(&s, &id, record(-5, Operator::Best));
    assert_api_error_message(negative.await, 500, GrpcCode::Internal, WRITE_FAILED);
    assert!(
        list(&c, &s, request(&id, Some(10)))
            .await
            .records
            .is_empty()
    );
    let zero = write(&c, &s, &id, 0, Operator::Best).await;
    assert_eq!(zero.score, 0);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn owner_records_and_paging() {
    let c = client();
    let b = three(&c).await;
    let mut by_mid = request(&b.id, Some(100));
    by_mid.owner_ids = vec![b.mid.user_id()];

    let with_mid = list(&c, &b.top, by_mid.clone()).await;
    assert_eq!(owners(&with_mid.owner_records), [b.mid.user_id()]);
    assert_eq!(
        scores(&with_mid),
        [30, 20, 10],
        "the owner is also in records"
    );
    by_mid.owner_ids.push(b.low.user_id());
    let with_two = list(&c, &b.top, by_mid.clone()).await;
    assert_eq!(scores_of(&with_two.owner_records), [20, 10]);
    by_mid.limit = None;
    let no_limit = list(&c, &b.top, by_mid).await;
    assert!(no_limit.records.is_empty(), "owner_ids with no limit");
    assert_eq!(scores_of(&no_limit.owner_records), [20, 10]);
    assert_paging(&c, &b).await;
}

fn scores_of(records: &[LeaderboardRecord]) -> Vec<i64> {
    records.iter().map(|record| record.score).collect()
}

async fn assert_paging(c: &Client, b: &Board) {
    let mut seen = Vec::new();
    let mut page = request(&b.id, Some(1));
    for _ in 0..10 {
        let reply = list(c, &b.top, page.clone()).await;
        seen.extend(owners(&reply.records));
        page.cursor = reply.next_cursor;
        if page.cursor.is_empty() {
            break;
        }
    }
    assert!(page.cursor.is_empty(), "the cursor never ran out");
    let expected = [b.top.user_id(), b.mid.user_id(), b.low.user_id()];
    assert_eq!(seen, expected);
    let one = list(c, &b.top, request(&b.id, None)).await;
    assert_eq!(scores(&one), [30], "no limit returns one record");
    assert!(!one.next_cursor.is_empty());
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_limits_and_bad_arguments() {
    let c = client();
    let b = three(&c).await;
    let s = &b.top;

    for limit in [0, -1, 1001] {
        let result = c.list_leaderboard_records(s, request(&b.id, Some(limit)));
        assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, LIST_LIMIT);
    }
    assert_eq!(
        list(&c, s, request(&b.id, Some(1000))).await.records.len(),
        3
    );
    let mut bad_owner = request(&b.id, Some(10));
    bad_owner.owner_ids = vec!["bad".to_owned()];
    let result = c.list_leaderboard_records(s, bad_owner);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, BAD_OWNERS);
    let mut bad_cursor = request(&b.id, Some(10));
    bad_cursor.cursor = "bad".to_owned();
    let result = c.list_leaderboard_records(s, bad_cursor);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, BAD_CURSOR);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn around_owner_lists_neighbours() {
    let c = client();
    let b = three(&c).await;
    let nobody = device_session(&c).await;

    let all = around(&c, &b.top, &b.id, &b.mid, Some(3)).await;
    assert_eq!(
        owners(&all.records),
        [b.top.user_id(), b.mid.user_id(), b.low.user_id()]
    );
    assert_eq!(
        (all.next_cursor.as_str(), all.prev_cursor.as_str()),
        ("", "")
    );
    let one = around(&c, &b.top, &b.id, &b.mid, Some(1)).await;
    assert_eq!(scores(&one), [20]);
    let default = around(&c, &b.top, &b.id, &b.mid, None).await;
    assert_eq!(scores(&default), [20], "no limit returns one record");
    let none = around(&c, &b.top, &b.id, &nobody, Some(3)).await;
    assert_eq!(none, LeaderboardRecordList::default());
    assert_around_cursor(&c, &b).await;
}

async fn assert_around_cursor(c: &Client, b: &Board) {
    let tail = around(c, &b.top, &b.id, &b.mid, Some(2)).await;
    assert_eq!(scores(&tail), [20, 10]);
    assert!(!tail.prev_cursor.is_empty());
    let cursor = Some(tail.prev_cursor.as_str());
    let before = c
        .list_leaderboard_records_around_owner(
            &b.top,
            &b.id,
            &b.mid.user_id(),
            Some(2),
            None,
            cursor,
        )
        .await
        .unwrap();
    assert_eq!(scores(&before), [30]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn around_owner_rejects_bad_arguments() {
    let c = client();
    let b = three(&c).await;
    let (s, id, owner) = (&b.top, &b.id, b.mid.user_id());

    for limit in [0, 101] {
        let result =
            c.list_leaderboard_records_around_owner(s, id, &owner, Some(limit), None, None);
        assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, AROUND_LIMIT);
    }
    let result = c.list_leaderboard_records_around_owner(s, id, "bad", Some(3), None, None);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, BAD_OWNER);
    let result = c.list_leaderboard_records_around_owner(s, id, &owner, Some(3), None, Some("bad"));
    assert_api_error_message(result.await, 500, GrpcCode::Internal, AROUND_CURSOR);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn expiry_selects_the_reset_window() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({"reset_schedule": "0 0 1 1 *"})).await;
    let stored = write(&c, &s, &id, 7, Operator::Best).await;
    let expiry = stored.expiry_time.unwrap().seconds;

    for (value, count) in [
        (None, 1),
        (Some(0), 1),
        (Some(expiry), 1),
        (Some(expiry - 1), 0),
        (Some(1), 0),
    ] {
        let mut page = request(&id, Some(10));
        page.expiry = value;
        assert_eq!(
            list(&c, &s, page).await.records.len(),
            count,
            "list {value:?}"
        );
        let page =
            c.list_leaderboard_records_around_owner(&s, &id, &s.user_id(), Some(3), value, None);
        assert_eq!(page.await.unwrap().records.len(), count, "around {value:?}");
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_removes_own_record() {
    let c = client();
    let b = three(&c).await;

    c.delete_leaderboard_record(&b.mid, &b.id).await.unwrap();

    let after = list(&c, &b.top, request(&b.id, Some(10))).await;
    assert_eq!(scores(&after), [30, 10]);
    c.delete_leaderboard_record(&b.mid, &b.id).await.unwrap();
    let nobody = device_session(&c).await;
    c.delete_leaderboard_record(&nobody, &b.id).await.unwrap();
    assert_eq!(
        scores(&list(&c, &b.top, request(&b.id, Some(10))).await),
        [30, 10]
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn encoded_leaderboard_id_round_trips() {
    let c = client();
    let s = device_session(&c).await;
    let id = create_leaderboard(&c, &s, json!({"id": format!("{} 100%", unique("lb"))})).await;

    let stored = write(&c, &s, &id, 5, Operator::Best).await;

    assert_eq!(stored.leaderboard_id, id);
    assert_eq!(scores(&list(&c, &s, request(&id, Some(10))).await), [5]);
    assert_eq!(scores(&around(&c, &s, &id, &s, Some(3)).await), [5]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn a_slash_in_the_id_never_reaches_the_server() {
    let c = client();
    let s = device_session(&c).await;
    let id = create_leaderboard(&c, &s, json!({"id": format!("{}/y", unique("lb"))})).await;

    let result = c
        .write_leaderboard_record(&s, &id, record(1, Operator::Best))
        .await;
    assert!(
        matches!(result, Err(Error::InvalidArgument(_))),
        "{result:?}"
    );
    // The leaderboard exists, yet the server decodes %2F before routing.
    let encoded = id.replace('/', "%2F");
    let request = HttpRequest {
        method: HttpMethod::Get,
        url: format!("{}/v2/leaderboard/{encoded}", common::server_url()),
        headers: vec![("Authorization".to_owned(), format!("Bearer {}", s.token()))],
        body: None,
        timeout: Duration::from_secs(10),
    };
    let response = ReqwestTransport::with_default_tls()
        .unwrap()
        .send(request)
        .await
        .unwrap();
    assert_eq!(response.status, 404);
    let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(body, json!({"code": 5, "message": "Not Found"}));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn an_owner_without_a_record_is_left_out() {
    let c = client();
    let b = three(&c).await;
    let nobody = device_session(&c).await;
    let mut page = request(&b.id, Some(100));
    page.owner_ids = vec![nobody.user_id()];

    let alone = list(&c, &b.top, page.clone()).await;
    assert!(alone.owner_records.is_empty());
    assert_eq!(scores(&alone), [30, 20, 10]);
    page.owner_ids.push(b.mid.user_id());
    let mixed = list(&c, &b.top, page).await;
    assert_eq!(owners(&mixed.owner_records), [b.mid.user_id()]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn metadata_comes_back_reserialised() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;
    let with_metadata = LeaderboardRecordWrite {
        metadata: r#"{"k":1}"#.to_owned(),
        ..record(1, Operator::Best)
    };

    let stored = c
        .write_leaderboard_record(&s, &id, with_metadata)
        .await
        .unwrap();

    assert_eq!(stored.metadata, r#"{"k": 1}"#);
    let listed = list(&c, &s, request(&id, Some(10))).await;
    assert_eq!(listed.records[0].metadata, r#"{"k": 1}"#);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn decrement_accepts_a_negative_score_and_other_operators_do_not() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;
    write(&c, &s, &id, 10, Operator::Best).await;

    let up = write(&c, &s, &id, -5, Operator::Decrement).await;
    assert_eq!((up.score, up.num_score), (15, 2));
    for op in [Operator::Best, Operator::Set, Operator::Increment] {
        let result = c.write_leaderboard_record(&s, &id, record(-5, op)).await;
        assert_api_error_message(result, 500, GrpcCode::Internal, WRITE_FAILED);
    }
    let decr = board(&c, &s, json!({"operator": "decr"})).await;
    let first = write(&c, &s, &decr, -5, Operator::NoOverride).await;
    assert_eq!(first.score, 0);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn a_negative_subscore_is_rejected() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;
    let negative = LeaderboardRecordWrite {
        subscore: -1,
        ..record(1, Operator::Best)
    };

    let result = c.write_leaderboard_record(&s, &id, negative).await;

    assert_api_error_message(result, 500, GrpcCode::Internal, WRITE_FAILED);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn metadata_must_be_a_json_object() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;

    for metadata in ["[1]", "1", "\"x\"", "null", " "] {
        let body = LeaderboardRecordWrite {
            metadata: metadata.to_owned(),
            ..record(1, Operator::Best)
        };
        let result = c.write_leaderboard_record(&s, &id, body).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, BAD_METADATA);
    }
    let padded = LeaderboardRecordWrite {
        metadata: r#"  {"a":1}"#.to_owned(),
        ..record(1, Operator::Best)
    };
    let stored = c.write_leaderboard_record(&s, &id, padded).await.unwrap();
    assert_eq!(stored.metadata, r#"{"a": 1}"#);
}

fn with_metadata(score: i64, op: Operator, metadata: &str) -> LeaderboardRecordWrite {
    LeaderboardRecordWrite {
        metadata: metadata.to_owned(),
        ..record(score, op)
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn an_unchanged_record_keeps_its_metadata_and_count() {
    let c = client();
    let s = device_session(&c).await;
    let id = board(&c, &s, json!({})).await;
    let first = with_metadata(10, Operator::Best, r#"{"v":1}"#);
    c.write_leaderboard_record(&s, &id, first).await.unwrap();

    let unchanged = [
        with_metadata(5, Operator::Best, r#"{"v":2}"#),
        with_metadata(10, Operator::Best, r#"{"v":3}"#),
        with_metadata(10, Operator::Set, r#"{"v":4}"#),
        with_metadata(0, Operator::Increment, r#"{"v":5}"#),
        with_metadata(0, Operator::Decrement, r#"{"v":6}"#),
    ];
    for write in unchanged {
        let label = format!("{write:?}");
        let stored = c.write_leaderboard_record(&s, &id, write).await.unwrap();
        assert_eq!(
            (stored.num_score, stored.metadata.as_str()),
            (1, r#"{"v": 1}"#),
            "{label}"
        );
    }
    let raised = c
        .write_leaderboard_record(&s, &id, record(20, Operator::Best))
        .await;
    let raised = raised.unwrap();
    assert_eq!(
        (raised.num_score, raised.metadata.as_str()),
        (2, r#"{"v": 1}"#)
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn owner_ids_with_a_cursor_and_no_limit_list_one_record() {
    let c = client();
    let b = three(&c).await;
    let first = list(&c, &b.top, request(&b.id, Some(1))).await;
    let mut page = request(&b.id, None);
    page.owner_ids = vec![b.mid.user_id()];
    page.cursor = first.next_cursor;

    let reply = list(&c, &b.top, page).await;

    assert_eq!(scores(&reply), [20]);
    assert_eq!(owners(&reply.owner_records), [b.mid.user_id()]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn dot_ids_never_reach_the_server() {
    let c = client();
    let s = device_session(&c).await;

    for id in [".", ".."] {
        let write = c.write_leaderboard_record(&s, id, record(1, Operator::Best));
        let write = write.await;
        assert!(
            matches!(write, Err(Error::InvalidArgument(_))),
            "{id}: {write:?}"
        );
        let owner = c.list_leaderboard_records_around_owner(&s, "lb", id, None, None, None);
        let owner = owner.await;
        assert!(
            matches!(owner, Err(Error::InvalidArgument(_))),
            "{id}: {owner:?}"
        );
    }
    let dotted = create_leaderboard(&c, &s, json!({"id": format!("{}.v2", unique("lb"))})).await;
    assert_eq!(write(&c, &s, &dotted, 3, Operator::Best).await.score, 3);
}
