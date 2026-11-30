//! Tournaments against a live Nakama server: joining, listing and the write
//! rules. Run with `cargo xtask itest`. The records half is in
//! `tournament_records.rs`.

mod common;

use common::{
    assert_api_error_message, client, create_tournament, device_session, joined_tournament, unique,
};
use nakama_client::api::write_tournament_record_request::TournamentRecordWrite;
use nakama_client::api::{
    LeaderboardRecord, ListTournamentRecordsRequest, ListTournamentsRequest, Operator, Tournament,
    TournamentList,
};
use nakama_client::transport::{HttpMethod, HttpRequest, HttpTransport, ReqwestTransport};
use nakama_client::{Client, Error, GrpcCode, Session};
use serde_json::json;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const NOT_FOUND: &str = "Tournament not found.";
const MUST_JOIN: &str = "Must join tournament before attempting to write value.";
const NOT_ACTIVE_WRITE: &str = "Tournament is not active and cannot accept new scores.";
const NOT_ACTIVE_JOIN: &str = "Tournament is not active and cannot accept new joins.";
const ENDED_WRITE: &str = "Tournament not found or has ended.";
const FULL_WRITE: &str = "Tournament has reached max size.";
const TIME_ORDER: &str = "Tournament end time must be greater than start time.";
const ENDED_LIST: &str = "Tournament has ended.";
const MAX_SIZE: &str = "Tournament cannot be joined as it has reached its max size.";
const MAX_ATTEMPTS: &str = "Reached allowed max number of score attempts.";
const AUTH_WRITE: &str = "Tournament only allows authoritative score submissions.";
const DELETE_FAILED: &str = "Error deleting score from tournament.";
const LIST_LIMIT: &str = "Limit must be between 1 and 100.";
const BAD_CURSOR: &str = "leaderboard cursor invalid";
const BAD_CATEGORY: &str = "failed to create tournament: category must be 0-127";
const CATEGORY_END: &str = "Tournament category end must be >=0 and <128.";
const CATEGORY_ORDER: &str = "Tournament category end must be greater than category start.";

/// A start far from now, and an end and a window far in the past.
const DAY: i64 = 86_400;
const LONG_AGO: i64 = 1_000_000_000;

fn now() -> i64 {
    let since_epoch = SystemTime::now().duration_since(UNIX_EPOCH);
    i64::try_from(since_epoch.unwrap().as_secs()).unwrap()
}

fn score(score: i64, operator: Operator) -> TournamentRecordWrite {
    TournamentRecordWrite {
        score,
        operator: operator as i32,
        ..Default::default()
    }
}

async fn write(c: &Client, s: &Session, id: &str, value: i64) -> LeaderboardRecord {
    let stored = c.write_tournament_record(s, id, score(value, Operator::Best));
    stored.await.unwrap()
}

/// A filter that lists only tournaments with a category in `from..=to`.
fn categories(from: u32, to: u32) -> ListTournamentsRequest {
    ListTournamentsRequest {
        category_start: Some(from),
        category_end: Some(to),
        limit: Some(100),
        ..Default::default()
    }
}

async fn list(c: &Client, s: &Session, request: ListTournamentsRequest) -> TournamentList {
    c.list_tournaments(s, request).await.unwrap()
}

fn ids(list: &TournamentList) -> Vec<&str> {
    let mut ids: Vec<&str> = list.tournaments.iter().map(|t| t.id.as_str()).collect();
    ids.sort_unstable();
    ids
}

fn sorted<'a>(ids: &[&'a String]) -> Vec<&'a str> {
    let mut ids: Vec<&str> = ids.iter().map(|id| id.as_str()).collect();
    ids.sort_unstable();
    ids
}

async fn find(c: &Client, s: &Session, id: &str, category: u32) -> Tournament {
    let found = list(c, s, categories(category, category)).await;
    let tournament = found.tournaments.into_iter().find(|t| t.id == id);
    tournament.expect("the tournament is listed")
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn join_is_required_before_a_write() {
    let c = client();
    let s = device_session(&c).await;
    let id = create_tournament(&c, &s, json!({"authoritative": false, "category": 10})).await;

    let early = c.write_tournament_record(&s, &id, score(5, Operator::Best));
    assert_api_error_message(early.await, 400, GrpcCode::FailedPrecondition, MUST_JOIN);
    c.join_tournament(&s, &id).await.unwrap();
    assert_eq!(write(&c, &s, &id, 5).await.num_score, 1);
    c.join_tournament(&s, &id).await.unwrap();
    assert_eq!(find(&c, &s, &id, 10).await.size, 1, "a second join");
    assert_eq!(write(&c, &s, &id, 6).await.num_score, 2, "kept its record");
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn a_write_needs_no_join_without_join_required() {
    let c = client();
    let s = device_session(&c).await;
    let settings = json!({"authoritative": false, "join_required": false});
    let id = create_tournament(&c, &s, settings).await;

    assert_eq!(write(&c, &s, &id, 5).await.score, 5);
    c.join_tournament(&s, &id).await.unwrap();
    assert_eq!(write(&c, &s, &id, 6).await.num_score, 2);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn join_rejections_are_pinned() {
    let c = client();
    let s = device_session(&c).await;
    let other = device_session(&c).await;
    let ended = json!({"start_time": LONG_AGO, "end_time": LONG_AGO + 100_000});
    let ended = create_tournament(&c, &s, ended).await;
    let full = create_tournament(&c, &s, json!({"max_size": 1})).await;

    let unknown = c.join_tournament(&s, &unique("missing"));
    assert_api_error_message(unknown.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let late = c.join_tournament(&s, &ended);
    assert_api_error_message(late.await, 400, GrpcCode::InvalidArgument, NOT_ACTIVE_JOIN);
    c.join_tournament(&s, &full).await.unwrap();
    let over = c.join_tournament(&other, &full);
    assert_api_error_message(over.await, 400, GrpcCode::InvalidArgument, MAX_SIZE);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn write_limits_are_enforced() {
    let c = client();
    let s = device_session(&c).await;
    let open = |max: u32| json!({"join_required": false, "max_num_score": max});

    let capped = joined_tournament(&c, &s, open(1)).await;
    write(&c, &s, &capped, 5).await;
    let second = c.write_tournament_record(&s, &capped, score(7, Operator::Best));
    assert_api_error_message(
        second.await,
        400,
        GrpcCode::FailedPrecondition,
        MAX_ATTEMPTS,
    );
    let required = joined_tournament(&c, &s, json!({"max_num_score": 1})).await;
    write(&c, &s, &required, 5).await;
    let ignored = write(&c, &s, &required, 7).await;
    assert_eq!((ignored.score, ignored.num_score), (5, 1), "silently kept");
    let listed = c.list_tournament_records(&s, request(&required)).await;
    assert_eq!(listed.unwrap().records[0].score, 5);
}

fn request(id: &str) -> ListTournamentRecordsRequest {
    ListTournamentRecordsRequest {
        tournament_id: id.to_owned(),
        ..Default::default()
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn the_active_window_gates_writes() {
    let c = client();
    let s = device_session(&c).await;
    let start = now() + 30 * DAY;
    let future = json!({"authoritative": false, "start_time": start, "end_time": start + DAY});
    let future = create_tournament(&c, &s, future).await;
    let ended = json!({
        "authoritative": false,
        "start_time": LONG_AGO,
        "end_time": LONG_AGO + 100_000,
    });
    let ended = create_tournament(&c, &s, ended).await;

    c.join_tournament(&s, &future).await.unwrap();
    let early = c.write_tournament_record(&s, &future, score(1, Operator::Best));
    assert_api_error_message(
        early.await,
        400,
        GrpcCode::FailedPrecondition,
        NOT_ACTIVE_WRITE,
    );
    let late = c.write_tournament_record(&s, &ended, score(1, Operator::Best));
    assert_api_error_message(late.await, 404, GrpcCode::NotFound, ENDED_WRITE);
    let listed = c.list_tournament_records(&s, request(&ended));
    assert_api_error_message(listed.await, 404, GrpcCode::NotFound, ENDED_LIST);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn unknown_and_authoritative_are_rejected() {
    let c = client();
    let s = device_session(&c).await;
    let unknown = unique("missing");
    let locked = create_tournament(&c, &s, json!({})).await;

    let write = c.write_tournament_record(&s, &unknown, score(1, Operator::Best));
    assert_api_error_message(write.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let records = c.list_tournament_records(&s, request(&unknown));
    assert_api_error_message(records.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let own = c.list_tournament_records_around_owner(&s, &unknown, &s.user_id(), None, None, None);
    assert_api_error_message(own.await, 404, GrpcCode::NotFound, NOT_FOUND);
    let delete = c.delete_tournament_record(&s, &unknown);
    assert_api_error_message(delete.await, 500, GrpcCode::Internal, DELETE_FAILED);
    let refused = c.write_tournament_record(&s, &locked, score(1, Operator::Best));
    assert_api_error_message(refused.await, 403, GrpcCode::PermissionDenied, AUTH_WRITE);
    let delete = c.delete_tournament_record(&s, &locked);
    assert_api_error_message(delete.await, 500, GrpcCode::Internal, DELETE_FAILED);
}

/// Which of `ids` a filtered list holds, in the order given.
fn holds(list: &TournamentList, ids: [&String; 3]) -> [bool; 3] {
    ids.map(|id| list.tournaments.iter().any(|t| &t.id == id))
}

/// A tournament in `category` whose window starts at `start` and ends at
/// `end`, or never when `end` is 0.
async fn window(c: &Client, s: &Session, category: u32, start: i64, end: i64) -> String {
    let settings = json!({"category": category, "start_time": start, "end_time": end});
    create_tournament(c, s, settings).await
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_filters_by_category_and_time() {
    let c = client();
    let s = device_session(&c).await;
    let start = now() + 30 * DAY;
    let near = create_tournament(&c, &s, json!({"category": 20})).await;
    let far = window(&c, &s, 21, start, start + 30 * DAY).await;
    let ended = window(&c, &s, 22, LONG_AGO, LONG_AGO + 100_000).await;
    let all = [&near, &far, &ended];

    let only = |category| list(&c, &s, categories(category, category));
    assert_eq!(holds(&only(20).await, all), [true, false, false]);
    assert_eq!(holds(&only(21).await, all), [false, true, false]);
    assert_eq!(holds(&only(22).await, all), [false, false, false]);
    let no_filter = list(&c, &s, categories(20, 22)).await;
    assert_eq!(holds(&no_filter, all), [true, true, false], "not the ended");
    let mut later = categories(20, 22);
    later.start_time = Some(u32::try_from(now() + DAY).unwrap());
    assert_eq!(holds(&list(&c, &s, later).await, all), [false, true, false]);
    let mut never = categories(20, 22);
    never.end_time = Some(0);
    assert_eq!(holds(&list(&c, &s, never).await, all), [true, false, false]);
    let mut by = categories(20, 22);
    by.end_time = Some(u32::try_from(now() + 90 * DAY).unwrap());
    assert_eq!(holds(&list(&c, &s, by).await, all), [false, true, true]);
}

/// Like [`categories`], limited to tournaments that start at `base` and end
/// within two days of it, so a test sees only its own.
fn narrowed(from: u32, to: u32, base: i64) -> ListTournamentsRequest {
    ListTournamentsRequest {
        start_time: Some(u32::try_from(base).unwrap()),
        end_time: Some(u32::try_from(base + 2 * DAY).unwrap()),
        ..categories(from, to)
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn both_category_bounds_apply() {
    let c = client();
    let s = device_session(&c).await;
    let base = now() + 500 * DAY;
    let low = window(&c, &s, 23, base, base + DAY).await;
    let mid = window(&c, &s, 24, base, base + DAY).await;
    let high = window(&c, &s, 25, base, base + DAY).await;
    let all = [&low, &mid, &high];

    for (from, to, expected) in [
        (24, 24, [false, true, false]),
        (23, 24, [true, true, false]),
        (24, 25, [false, true, true]),
        (23, 25, [true, true, true]),
    ] {
        let found = list(&c, &s, narrowed(from, to, base)).await;
        assert_eq!(holds(&found, all), expected, "{from} to {to}");
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_limits_and_cursor() {
    let c = client();
    let s = device_session(&c).await;
    let base = now() + 400 * DAY;
    let mut made = Vec::new();
    for _ in 0..3 {
        made.push(window(&c, &s, 30, base, base + DAY).await);
    }
    let made: Vec<&String> = made.iter().collect();
    let mine = narrowed(30, 30, base);

    for limit in [0, -1, 101, 1000] {
        let page = ListTournamentsRequest {
            limit: Some(limit),
            ..mine.clone()
        };
        let result = c.list_tournaments(&s, page);
        assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, LIST_LIMIT);
    }
    let none = ListTournamentsRequest {
        limit: None,
        ..mine.clone()
    };
    assert_eq!(ids(&list(&c, &s, none).await), sorted(&made), "no limit");
    assert_eq!(ids(&list(&c, &s, mine.clone()).await), sorted(&made));
    assert_paging(&c, &s, mine, &made).await;
}

async fn assert_paging(c: &Client, s: &Session, mine: ListTournamentsRequest, made: &[&String]) {
    let mut seen: Vec<String> = Vec::new();
    let mut page = ListTournamentsRequest {
        limit: Some(1),
        ..mine
    };
    for _ in 0..10 {
        let reply = list(c, s, page.clone()).await;
        assert!(reply.tournaments.len() <= 1);
        seen.extend(reply.tournaments.into_iter().map(|t| t.id));
        page.cursor = reply.cursor;
        if page.cursor.is_empty() {
            break;
        }
    }
    assert!(page.cursor.is_empty(), "the cursor never ran out");
    seen.sort_unstable();
    assert_eq!(
        seen.iter().map(String::as_str).collect::<Vec<_>>(),
        sorted(made)
    );
    page.cursor = "bad".to_owned();
    let result = c.list_tournaments(s, page);
    assert_api_error_message(result.await, 500, GrpcCode::Unknown, BAD_CURSOR);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn category_range_is_pinned() {
    let c = client();
    let s = device_session(&c).await;
    let top = create_tournament(&c, &s, json!({"category": 127})).await;
    let bottom = create_tournament(&c, &s, json!({"category": 0})).await;

    assert_eq!(find(&c, &s, &top, 127).await.category, 127);
    assert_eq!(find(&c, &s, &bottom, 0).await.category, 0);
    let too_high = c.rpc(
        &s,
        "clientrpc.create_tournament",
        Some(r#"{"category":128}"#),
    );
    assert_api_error_message(too_high.await, 500, GrpcCode::Internal, BAD_CATEGORY);
    let too_low = c.rpc(
        &s,
        "clientrpc.create_tournament",
        Some(r#"{"category":-1}"#),
    );
    assert_api_error_message(too_low.await, 500, GrpcCode::Internal, BAD_CATEGORY);
    let mut end = categories(0, 128);
    end.category_start = None;
    let result = c.list_tournaments(&s, end);
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, CATEGORY_END);
    let result = c.list_tournaments(&s, categories(5, 4));
    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, CATEGORY_ORDER);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn bad_path_ids_never_reach_the_server() {
    let c = client();
    let s = device_session(&c).await;

    for id in ["a/b", ".", ".."] {
        let join = c.join_tournament(&s, id).await;
        assert!(
            matches!(join, Err(Error::InvalidArgument(_))),
            "{id}: {join:?}"
        );
        let around = c.list_tournament_records_around_owner(&s, "t", id, None, None, None);
        let around = around.await;
        assert!(
            matches!(around, Err(Error::InvalidArgument(_))),
            "{id}: {around:?}"
        );
    }
    // The server decodes %2F before routing, so no id with a slash is reachable.
    let request = HttpRequest {
        method: HttpMethod::Get,
        url: format!("{}/v2/tournament/a%2Fb", common::server_url()),
        headers: vec![("Authorization".to_owned(), format!("Bearer {}", s.token()))],
        body: None,
        timeout: Duration::from_secs(10),
    };
    let transport = ReqwestTransport::with_default_tls().unwrap();
    let response = transport.send(request).await.unwrap();
    assert_eq!(response.status, 404);
    let body: serde_json::Value = serde_json::from_slice(&response.body).unwrap();
    assert_eq!(body, json!({"code": 5, "message": "Not Found"}));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn a_full_tournament_refuses_a_first_write_without_join_required() {
    let c = client();
    let a = device_session(&c).await;
    let b = device_session(&c).await;
    let settings = json!({"authoritative": false, "join_required": false, "max_size": 1});
    let id = create_tournament(&c, &a, settings).await;

    write(&c, &a, &id, 5).await;

    let second = c.write_tournament_record(&b, &id, score(5, Operator::Best));
    assert_api_error_message(second.await, 400, GrpcCode::FailedPrecondition, FULL_WRITE);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn without_max_size_the_size_stays_zero() {
    let c = client();
    let s = device_session(&c).await;
    let id = joined_tournament(&c, &s, json!({"category": 11, "max_size": 0})).await;
    write(&c, &s, &id, 5).await;

    let tournament = find(&c, &s, &id, 11).await;

    assert_eq!(tournament.size, 0);
    assert_eq!(tournament.max_size, 2_147_483_647);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn an_end_time_before_the_start_time_is_rejected() {
    let c = client();
    let s = device_session(&c).await;
    let start = u32::try_from(now() + DAY).unwrap();
    let backwards = ListTournamentsRequest {
        start_time: Some(start),
        end_time: Some(start - 1),
        ..Default::default()
    };

    let result = c.list_tournaments(&s, backwards);

    assert_api_error_message(result.await, 400, GrpcCode::InvalidArgument, TIME_ORDER);
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn created_tournaments_get_distinct_ids() {
    let c = client();
    let s = device_session(&c).await;

    let creates = (0..32).map(|_| create_tournament(&c, &s, json!({})));
    let mut ids = futures::future::join_all(creates).await;

    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 32);
}
