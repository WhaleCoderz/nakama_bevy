//! Tournament records against a live Nakama server: writing, listing and
//! deleting. Run with `cargo xtask itest`. Joining and listing tournaments
//! are in `tournaments.rs`.

mod common;

use common::{assert_api_error_message, client, device_session, joined_tournament};
use nakama_client::api::write_tournament_record_request::TournamentRecordWrite;
use nakama_client::api::{
    LeaderboardRecord, ListTournamentRecordsRequest, ListTournamentsRequest, Operator,
    TournamentRecordList,
};
use nakama_client::{Client, GrpcCode, Session};
use serde_json::json;

const LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";
const BAD_OWNERS: &str = "One or more owner IDs are invalid.";
const BAD_OWNER: &str = "Invalid owner ID provided.";
const BAD_CURSOR: &str = "Cursor is invalid or expired.";
const AROUND_CURSOR: &str = "Error querying records from leaderboard.";
const BAD_METADATA: &str = "Metadata value must be JSON, if provided.";
const WRITE_FAILED: &str = "Error writing score to tournament.";
const MUST_JOIN: &str = "Must join tournament before attempting to write value.";

fn record(score: i64, operator: Operator) -> TournamentRecordWrite {
    TournamentRecordWrite {
        score,
        operator: operator as i32,
        ..Default::default()
    }
}

async fn write(c: &Client, s: &Session, id: &str, score: i64, op: Operator) -> LeaderboardRecord {
    let stored = c.write_tournament_record(s, id, record(score, op)).await;
    stored.unwrap()
}

fn request(id: &str, limit: Option<i32>) -> ListTournamentRecordsRequest {
    ListTournamentRecordsRequest {
        tournament_id: id.to_owned(),
        limit,
        ..Default::default()
    }
}

async fn list(
    c: &Client,
    s: &Session,
    request: ListTournamentRecordsRequest,
) -> TournamentRecordList {
    c.list_tournament_records(s, request).await.unwrap()
}

async fn around(
    c: &Client,
    s: &Session,
    id: &str,
    owner: &Session,
    limit: Option<u32>,
) -> TournamentRecordList {
    let page = c.list_tournament_records_around_owner(s, id, &owner.user_id(), limit, None, None);
    page.await.unwrap()
}

fn scores_of(records: &[LeaderboardRecord]) -> Vec<i64> {
    records.iter().map(|record| record.score).collect()
}

fn scores(list: &TournamentRecordList) -> Vec<i64> {
    scores_of(&list.records)
}

fn owners(records: &[LeaderboardRecord]) -> Vec<String> {
    records.iter().map(|r| r.owner_id.clone()).collect()
}

/// A tournament with three joined users at scores 30, 20 and 10.
struct Cup {
    id: String,
    top: Session,
    mid: Session,
    low: Session,
}

async fn three(c: &Client) -> Cup {
    three_in(c, 1).await
}

/// Like [`three`], in a tournament of `category`.
async fn three_in(c: &Client, category: u32) -> Cup {
    let top = device_session(c).await;
    let settings = json!({"max_num_score": 10, "category": category});
    let id = joined_tournament(c, &top, settings).await;
    let mid = device_session(c).await;
    let low = device_session(c).await;
    for (user, score) in [(&top, 30), (&mid, 20), (&low, 10)] {
        c.join_tournament(user, &id).await.unwrap();
        write(c, user, &id, score, Operator::Best).await;
    }
    Cup { id, top, mid, low }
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
    assert_eq!(scores(&with_mid), [30, 20, 10]);
    assert_eq!(with_mid.rank_count, 3);
    by_mid.owner_ids.push(b.low.user_id());
    let with_two = list(&c, &b.top, by_mid.clone()).await;
    assert_eq!(scores_of(&with_two.owner_records), [20, 10]);
    by_mid.limit = None;
    let no_limit = list(&c, &b.top, by_mid).await;
    assert_eq!(
        scores(&no_limit),
        [30, 20, 10],
        "no limit: ten by default, and there are three"
    );
    assert_eq!(scores_of(&no_limit.owner_records), [20, 10]);
    assert_paging(&c, &b).await;
}

async fn assert_paging(c: &Client, b: &Cup) {
    let mut seen = Vec::new();
    let mut page = request(&b.id, Some(1));
    for _ in 0..10 {
        let reply = list(c, &b.top, page.clone()).await;
        assert_eq!(reply.records.len(), 1);
        seen.extend(owners(&reply.records));
        page.cursor = reply.next_cursor;
        if page.cursor.is_empty() {
            break;
        }
    }
    assert!(page.cursor.is_empty(), "the cursor never ran out");
    let expected = [b.top.user_id(), b.mid.user_id(), b.low.user_id()];
    assert_eq!(seen, expected);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_limits_and_bad_arguments() {
    let c = client();
    let b = three(&c).await;
    let s = &b.top;

    for limit in [0, -1, 101, 1000, 1001] {
        let result = c.list_tournament_records(s, request(&b.id, Some(limit)));
        assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, LIMIT);
    }
    assert_eq!(
        scores(&list(&c, s, request(&b.id, Some(100))).await).len(),
        3
    );
    assert_eq!(scores(&list(&c, s, request(&b.id, None)).await).len(), 3);
    let mut bad_owner = request(&b.id, Some(10));
    bad_owner.owner_ids = vec!["bad".to_owned()];
    let result = c.list_tournament_records(s, bad_owner);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, BAD_OWNERS);
    let mut bad_cursor = request(&b.id, Some(10));
    bad_cursor.cursor = "bad".to_owned();
    let result = c.list_tournament_records(s, bad_cursor);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, BAD_CURSOR);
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
    assert_eq!(
        scores(&default),
        [30, 20, 10],
        "no limit: 100 by default, and there are three"
    );
    let none = around(&c, &b.top, &b.id, &nobody, Some(3)).await;
    assert_eq!(none, TournamentRecordList::default());
    assert_around_cursor(&c, &b).await;
}

async fn assert_around_cursor(c: &Client, b: &Cup) {
    let tail = around(c, &b.top, &b.id, &b.mid, Some(2)).await;
    assert_eq!(scores(&tail), [20, 10]);
    assert!(!tail.prev_cursor.is_empty());
    let cursor = Some(tail.prev_cursor.as_str());
    let before = c
        .list_tournament_records_around_owner(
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
        let result = c.list_tournament_records_around_owner(s, id, &owner, Some(limit), None, None);
        assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, LIMIT);
    }
    let result = c.list_tournament_records_around_owner(s, id, "bad", Some(3), None, None);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, BAD_OWNER);
    let result = c.list_tournament_records_around_owner(s, id, &owner, Some(3), None, Some("bad"));
    assert_api_error_message(result.await, 500, GrpcCode::Internal, AROUND_CURSOR);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn expiry_selects_nothing_but_the_current_window() {
    let c = client();
    let b = three(&c).await;
    let stored = list(&c, &b.top, request(&b.id, Some(1))).await;
    assert_eq!(stored.records[0].expiry_time, None, "no reset schedule");

    for (value, count) in [
        (None, 3),
        (Some(0), 3),
        (Some(1), 0),
        (Some(2_000_000_000), 0),
    ] {
        let mut page = request(&b.id, Some(10));
        page.expiry = value;
        assert_eq!(
            list(&c, &b.top, page).await.records.len(),
            count,
            "list {value:?}"
        );
        let owner = b.mid.user_id();
        let page =
            c.list_tournament_records_around_owner(&b.top, &b.id, &owner, Some(3), value, None);
        assert_eq!(page.await.unwrap().records.len(), count, "around {value:?}");
    }
}

async fn size_of(c: &Client, s: &Session, id: &str, category: u32) -> u32 {
    let request = ListTournamentsRequest {
        category_start: Some(category),
        category_end: Some(category),
        limit: Some(100),
        ..Default::default()
    };
    let found = c.list_tournaments(s, request).await.unwrap();
    found.tournaments.iter().find(|t| t.id == id).unwrap().size
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn delete_removes_own_record_and_the_join() {
    let c = client();
    let b = three_in(&c, 50).await;
    assert_eq!(size_of(&c, &b.top, &b.id, 50).await, 3);

    c.delete_tournament_record(&b.mid, &b.id).await.unwrap();

    let after = list(&c, &b.top, request(&b.id, Some(10))).await;
    assert_eq!(scores(&after), [30, 10]);
    assert_eq!(size_of(&c, &b.top, &b.id, 50).await, 2, "the join went too");
    c.delete_tournament_record(&b.mid, &b.id).await.unwrap();
    let nobody = device_session(&c).await;
    c.delete_tournament_record(&nobody, &b.id).await.unwrap();
    let rewrite = c.write_tournament_record(&b.mid, &b.id, record(5, Operator::Best));
    assert_api_error_message(rewrite.await, 400, GrpcCode::FailedPrecondition, MUST_JOIN);
    c.join_tournament(&b.mid, &b.id).await.unwrap();
    assert_eq!(
        write(&c, &b.mid, &b.id, 5, Operator::Best).await.num_score,
        1
    );
}

/// A tournament with operator `operator`, then writes of `first` and `second`
/// with `ops`; returns the stored `(score, num_score)` after each.
async fn two_writes(
    c: &Client,
    s: &Session,
    operator: &str,
    ops: (Operator, Operator),
    scores: (i64, i64),
) -> [(i64, i32); 2] {
    let settings = json!({"operator": operator, "max_num_score": 10});
    let id = joined_tournament(c, s, settings).await;
    let one = write(c, s, &id, scores.0, ops.0).await;
    let two = write(c, s, &id, scores.1, ops.1).await;
    [(one.score, one.num_score), (two.score, two.num_score)]
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn operators_change_the_second_write() {
    let c = client();
    let s = device_session(&c).await;
    let cases = [
        (Operator::Best, 4, (10, 2)),
        (Operator::Best, 20, (20, 2)),
        (Operator::Set, 4, (4, 2)),
        (Operator::Set, 20, (20, 2)),
        (Operator::Increment, 4, (14, 2)),
        (Operator::Increment, 20, (30, 2)),
        (Operator::Decrement, 4, (6, 2)),
        (Operator::Decrement, 20, (0, 2)),
    ];
    for (op, score, expected) in cases {
        let ops = (Operator::Best, op);
        let [first, second] = two_writes(&c, &s, "best", ops, (10, score)).await;
        assert_eq!((first, second), ((10, 1), expected), "{op:?} {score}");
    }
    for (operator, first, second) in [
        ("best", (10, 1), (10, 2)),
        ("set", (10, 1), (4, 2)),
        ("incr", (10, 1), (14, 2)),
        ("decr", (0, 1), (0, 2)),
    ] {
        let ops = (Operator::NoOverride, Operator::NoOverride);
        let got = two_writes(&c, &s, operator, ops, (10, 4)).await;
        assert_eq!(got, [first, second], "{operator}");
    }
}

fn with_metadata(score: i64, op: Operator, metadata: &str) -> TournamentRecordWrite {
    TournamentRecordWrite {
        metadata: metadata.to_owned(),
        ..record(score, op)
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn an_unchanged_write_still_counts_and_replaces_metadata() {
    let c = client();
    let s = device_session(&c).await;
    let id = joined_tournament(&c, &s, json!({"max_num_score": 10})).await;
    let first = with_metadata(10, Operator::Best, r#"{"v":1}"#);
    let stored = c.write_tournament_record(&s, &id, first).await.unwrap();
    assert_eq!(
        (stored.num_score, stored.metadata.as_str()),
        (1, r#"{"v": 1}"#)
    );

    let unchanged = [
        (
            with_metadata(5, Operator::Best, r#"{"v":2}"#),
            2,
            r#"{"v": 2}"#,
        ),
        (
            with_metadata(10, Operator::Set, r#"{"v":3}"#),
            3,
            r#"{"v": 3}"#,
        ),
        (
            with_metadata(0, Operator::Increment, r#"{"v":4}"#),
            4,
            r#"{"v": 4}"#,
        ),
        (
            with_metadata(0, Operator::Decrement, r#"{"v":5}"#),
            5,
            r#"{"v": 5}"#,
        ),
        (with_metadata(5, Operator::Best, ""), 6, r#"{"v": 5}"#),
    ];
    for (write, count, metadata) in unchanged {
        let label = format!("{write:?}");
        let stored = c.write_tournament_record(&s, &id, write).await.unwrap();
        assert_eq!(stored.score, 10, "{label}");
        assert_eq!(
            (stored.num_score, stored.metadata.as_str()),
            (count, metadata),
            "{label}"
        );
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn metadata_must_be_a_json_object() {
    let c = client();
    let s = device_session(&c).await;
    let id = joined_tournament(&c, &s, json!({"max_num_score": 10})).await;

    for metadata in ["not json", "[1]", "1", "\"x\"", "null"] {
        let body = with_metadata(1, Operator::Best, metadata);
        let result = c.write_tournament_record(&s, &id, body).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, BAD_METADATA);
    }
    let padded = with_metadata(1, Operator::Best, r#"  {"a":1}"#);
    let stored = c.write_tournament_record(&s, &id, padded).await.unwrap();
    assert_eq!(stored.metadata, r#"{"a": 1}"#);
    let listed = list(&c, &s, request(&id, Some(10))).await;
    assert_eq!(listed.records[0].metadata, r#"{"a": 1}"#);
    let blank = c
        .write_tournament_record(&s, &id, with_metadata(1, Operator::Best, ""))
        .await;
    assert_eq!(
        blank.unwrap().metadata,
        r#"{"a": 1}"#,
        "empty keeps the stored"
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn negative_scores_are_pinned() {
    let c = client();
    let s = device_session(&c).await;
    let fresh = || joined_tournament(&c, &s, json!({"max_num_score": 10}));

    let id = fresh().await;
    assert_eq!(write(&c, &s, &id, -5, Operator::Best).await.score, 0);
    for op in [Operator::Set, Operator::Increment] {
        let id = fresh().await;
        let result = c.write_tournament_record(&s, &id, record(-5, op)).await;
        assert_api_error_message(result, 500, GrpcCode::Internal, WRITE_FAILED);
    }
    let id = fresh().await;
    assert_eq!(write(&c, &s, &id, -5, Operator::Decrement).await.score, 5);
    write(&c, &s, &id, 15, Operator::Set).await;
    assert_eq!(write(&c, &s, &id, -5, Operator::Best).await.score, 15);
    assert_eq!(write(&c, &s, &id, -5, Operator::Increment).await.score, 10);
    let result = c
        .write_tournament_record(&s, &id, record(-50, Operator::Set))
        .await;
    assert_api_error_message(result, 500, GrpcCode::Internal, WRITE_FAILED);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn big_scores_and_subscores() {
    let c = client();
    let s = device_session(&c).await;
    let id = joined_tournament(&c, &s, json!({"max_num_score": 10})).await;
    let big = 9_007_199_254_740_993;
    let with_sub = |subscore| TournamentRecordWrite {
        score: big,
        subscore,
        operator: Operator::Best as i32,
        ..Default::default()
    };

    let stored = c
        .write_tournament_record(&s, &id, with_sub(-1))
        .await
        .unwrap();
    assert_eq!(
        (stored.score, stored.subscore),
        (big, 0),
        "negative subscore"
    );
    for (subscore, expected) in [(7, 7), (9, 9), (3, 9)] {
        let stored = c.write_tournament_record(&s, &id, with_sub(subscore)).await;
        assert_eq!(stored.unwrap().subscore, expected, "subscore {subscore}");
    }
    assert_eq!(scores(&list(&c, &s, request(&id, Some(10))).await), [big]);
}

/// A tournament with `count` users, user `i` (from 1) holding score `i`.
async fn crowd(c: &Client, count: i64) -> (String, Session) {
    let first = device_session(c).await;
    let id = joined_tournament(c, &first, json!({"max_num_score": 10})).await;
    write(c, &first, &id, count, Operator::Best).await;
    for score in 1..count {
        let user = device_session(c).await;
        c.join_tournament(&user, &id).await.unwrap();
        write(c, &user, &id, score, Operator::Best).await;
    }
    (id, first)
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn no_limit_lists_ten_records_and_a_cursor() {
    let c = client();
    let (id, s) = crowd(&c, 12).await;

    let page = list(&c, &s, request(&id, None)).await;

    assert_eq!(scores(&page), [12, 11, 10, 9, 8, 7, 6, 5, 4, 3]);
    assert!(!page.next_cursor.is_empty());
    assert_eq!(
        list(&c, &s, request(&id, Some(100))).await.records.len(),
        12
    );
    let mut owned = request(&id, None);
    owned.owner_ids = vec![s.user_id()];
    let with_owner = list(&c, &s, owned.clone()).await;
    assert_eq!(scores(&with_owner).len(), 10, "owner_ids without a cursor");
    owned.cursor = page.next_cursor;
    let with_cursor = list(&c, &s, owned).await;
    assert!(with_cursor.records.is_empty(), "owner_ids and a cursor");
    assert_eq!(scores_of(&with_cursor.owner_records), [12]);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn without_join_required_the_first_write_is_the_score_sent() {
    let c = client();
    let s = device_session(&c).await;
    let fresh = || async {
        let settings = json!({"authoritative": false, "join_required": false});
        common::create_tournament(&c, &s, settings).await
    };

    let id = fresh().await;
    let result = c.write_tournament_record(&s, &id, record(-5, Operator::Best));
    assert_api_error_message(result.await, 500, GrpcCode::Internal, WRITE_FAILED);
    let id = fresh().await;
    assert_eq!(write(&c, &s, &id, -5, Operator::Decrement).await.score, 0);
    let id = fresh().await;
    let negative = TournamentRecordWrite {
        subscore: -1,
        ..record(5, Operator::Best)
    };
    let result = c.write_tournament_record(&s, &id, negative).await;
    assert_api_error_message(result, 500, GrpcCode::Internal, WRITE_FAILED);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn an_ascending_joined_tournament_keeps_the_joined_zero() {
    let c = client();
    let s = device_session(&c).await;
    let settings = json!({"sort_order": "asc", "max_num_score": 10});
    let id = joined_tournament(&c, &s, settings).await;

    let first = write(&c, &s, &id, 10, Operator::Best).await;
    let second = write(&c, &s, &id, 5, Operator::Best).await;

    assert_eq!((first.score, first.num_score), (0, 1));
    assert_eq!((second.score, second.num_score), (0, 2));
}
