//! Events, matchmaker stats and match listing against a live Nakama server;
//! run with `cargo xtask itest`.
//!
//! Matches are server-global and other test binaries create matches on the
//! same server, so every assertion is about this test's own match ids, found
//! through a label or a query carrying a unique tag.

mod common;

use common::{
    assert_api_error_message, client, connected_socket, device_session, next_event, server_url,
    unique,
};
use nakama_client::api::{Event, ListMatchesRequest};
use nakama_client::transport::{HttpMethod, HttpRequest, HttpTransport, ReqwestTransport};
use nakama_client::{Client, GrpcCode, Protocol, RealtimeEvent, Session};
use serde_json::json;
use std::collections::HashMap;
use std::time::Duration;

const LIMIT: &str = "Invalid limit - limit must be between 1 and 100.";
const MIN_NEGATIVE: &str = "Minimum size must be 0 or above.";
const MAX_NEGATIVE: &str = "Maximum size must be 0 or above.";
const MAX_BELOW_MIN: &str =
    "Maximum size must be greater than or equal to minimum size when both are specified.";
const LABEL_RELAYED: &str = "Label filtering is not supported for non-authoritative matches.";
const QUERY_RELAYED: &str = "Query filtering is not supported for non-authoritative matches.";
/// The index behind match listing catches up in the background, so a list
/// is retried: `POLLS` tries, `POLL_EVERY` apart, 15 seconds in all.
const POLLS: u32 = 60;
const POLL_EVERY: Duration = Duration::from_millis(250);
const NO_FILTER: ListMatchesRequest = ListMatchesRequest {
    limit: None,
    authoritative: None,
    label: None,
    min_size: None,
    max_size: None,
    query: None,
};

/// A tag no other test uses, safe inside a JSON label and a query term.
fn tag() -> String {
    unique("tag").replace('-', "")
}

/// Creates an authoritative match with `label` and returns its id.
async fn auth_match(c: &Client, s: &Session, label: &str) -> String {
    let payload = json!({ "label": label }).to_string();
    let reply = c
        .rpc(s, "clientrpc.create_authoritative_match", Some(&payload))
        .await
        .expect("create_authoritative_match rpc failed");
    let reply: serde_json::Value = serde_json::from_str(&reply.payload).unwrap();
    reply["match_id"].as_str().unwrap().to_owned()
}

/// The label of a match in the group `tag`, as JSON so a query can reach it.
fn json_label(tag: &str, mode: &str) -> String {
    json!({ "mode": mode, "tag": tag }).to_string()
}

/// The query that selects the matches of the group `tag`.
fn in_group(tag: &str) -> String {
    format!("+label.tag:{tag}")
}

fn request(query: &str) -> ListMatchesRequest {
    ListMatchesRequest {
        query: Some(query.to_owned()),
        limit: Some(100),
        ..NO_FILTER
    }
}

/// The ids `request` lists, once `done` accepts them; panics after `POLLS`.
async fn settle(
    c: &Client,
    s: &Session,
    request: ListMatchesRequest,
    done: impl Fn(&[String]) -> bool,
) -> Vec<String> {
    let mut last = Vec::new();
    for _ in 0..POLLS {
        let list = c.list_matches(s, request.clone()).await.unwrap();
        last = list.matches.into_iter().map(|m| m.match_id).collect();
        if done(&last) {
            return last;
        }
        tokio::time::sleep(POLL_EVERY).await;
    }
    panic!("the listing never settled for {request:?}, last answer {last:?}");
}

/// Waits until `request` lists exactly `want`, in any order. An empty `want`
/// passes on the first answer, so call it with `&[]` only after a `lists_*`
/// call in the same test has seen the matches it must leave out.
async fn lists_exactly(c: &Client, s: &Session, request: ListMatchesRequest, want: &[&String]) {
    let mut want: Vec<_> = want.iter().map(|id| id.as_str()).collect();
    want.sort_unstable();
    settle(c, s, request, |ids| {
        let mut got: Vec<_> = ids.iter().map(String::as_str).collect();
        got.sort_unstable();
        got == want
    })
    .await;
}

/// Waits until `request` lists every id in `want`, and returns what it lists.
async fn lists_all(
    c: &Client,
    s: &Session,
    request: ListMatchesRequest,
    want: &[&String],
) -> Vec<String> {
    settle(c, s, request, |ids| want.iter().all(|w| ids.contains(w))).await
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn event_is_accepted() {
    let c = client();
    let s = device_session(&c).await;
    let at = pbjson_types::Timestamp {
        seconds: 1_700_000_000,
        nanos: 5,
    };
    let plain = Event {
        name: "level_up".into(),
        properties: HashMap::from([("level".to_owned(), "3".to_owned())]),
        ..Event::default()
    };
    let stamped = Event {
        timestamp: Some(at),
        ..plain.clone()
    };
    let external = Event {
        external: true,
        ..plain.clone()
    };

    for event in [plain, stamped, external, Event::default()] {
        let sent = format!("{event:?}");
        let result = c.event(&s, event).await;
        assert_eq!(result.unwrap(), (), "{sent}");
    }
}

/// A raw `GET /v2/matchmaker/stats`, to see the JSON key names and types.
async fn raw_stats(s: &Session) -> serde_json::Value {
    let request = HttpRequest {
        method: HttpMethod::Get,
        url: format!("{}/v2/matchmaker/stats", server_url()),
        headers: vec![("Authorization".to_owned(), format!("Bearer {}", s.token()))],
        body: None,
        timeout: Duration::from_secs(10),
    };
    let response = ReqwestTransport::with_default_tls()
        .unwrap()
        .send(request)
        .await
        .unwrap();
    assert_eq!(response.status, 200);
    serde_json::from_slice(&response.body).unwrap()
}

/// Matches two fresh users through the matchmaker, and returns once the
/// server has told one of them.
async fn pair_users() {
    let (_ca, _sa, a) = connected_socket(Protocol::Protobuf).await;
    let (_cb, _sb, b) = connected_socket(Protocol::Protobuf).await;
    let room = unique("room").replace('-', "");
    let query = format!("+properties.room:{room}");
    let props = HashMap::from([("room".to_owned(), room)]);
    let mut events = a.events();
    for socket in [&a, &b] {
        let ticket = socket.add_matchmaker(2, 2, &query, props.clone(), HashMap::new(), None);
        ticket.await.unwrap();
    }
    next_event(&mut events, |event| match event {
        RealtimeEvent::MatchmakerMatched(m) => Some(m),
        _ => None,
    })
    .await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn matchmaker_stats_answer() {
    let c = client();
    let s = device_session(&c).await;

    pair_users().await;

    // Other binaries matchmake on this server and the numbers are a shared
    // snapshot, so no count and no non-empty list is pinned: only the type of
    // every field the server sends.
    let stats = c.get_matchmaker_stats(&s).await.unwrap();
    for done in &stats.completions {
        let (created, completed) = (done.create_time.as_ref(), done.complete_time.as_ref());
        assert!(created.is_some() && completed.is_some(), "{done:?}");
        assert!(completed.unwrap().seconds >= created.unwrap().seconds);
    }
    let raw = raw_stats(&s).await;
    assert!(raw.is_object(), "{raw}");
    let kind = |key: &str, ok: fn(&serde_json::Value) -> bool| {
        assert!(raw.get(key).is_none_or(ok), "{key} in {raw}");
    };
    kind("ticket_count", serde_json::Value::is_number);
    kind("oldest_ticket_create_time", serde_json::Value::is_string);
    kind("completions", |v| {
        v.as_array().is_some_and(|all| {
            all.iter()
                .all(|c| c["create_time"].is_string() && c["complete_time"].is_string())
        })
    });
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn list_matches_tells_the_kinds_apart() {
    let c = client();
    let (_c1, s, one) = connected_socket(Protocol::Protobuf).await;
    let (_c2, _s2, two) = connected_socket(Protocol::Protobuf).await;
    let (_c3, _s3, three) = connected_socket(Protocol::Protobuf).await;
    let label = unique("kind");
    let authoritative = auth_match(&c, &s, &label).await;
    let relayed = one.create_match("").await.unwrap().match_id;
    // Three users in each match: a size of 3 isolates both from the matches
    // of every other test, and only `authoritative` tells these two apart.
    for socket in [&one, &two, &three] {
        socket
            .join_match(&authoritative, HashMap::new())
            .await
            .unwrap();
    }
    for socket in [&two, &three] {
        socket.join_match(&relayed, HashMap::new()).await.unwrap();
    }
    let threes = |authoritative: Option<bool>| ListMatchesRequest {
        authoritative,
        min_size: Some(3),
        max_size: Some(3),
        limit: Some(100),
        ..NO_FILTER
    };

    lists_all(&c, &s, threes(None), &[&authoritative, &relayed]).await;
    let auth_only = lists_all(&c, &s, threes(Some(true)), &[&authoritative]).await;
    assert!(!auth_only.contains(&relayed));
    let relayed_only = lists_all(&c, &s, threes(Some(false)), &[&relayed]).await;
    assert!(!relayed_only.contains(&authoritative));
    let named = ListMatchesRequest {
        label: Some(label.clone()),
        ..threes(Some(true))
    };
    lists_exactly(&c, &s, named, &[&authoritative]).await;
    check_kind_fields(&c, &s, threes(None), &authoritative, &relayed, &label).await;
}

/// The fields that differ between an authoritative and a relayed match.
async fn check_kind_fields(
    c: &Client,
    s: &Session,
    request: ListMatchesRequest,
    authoritative: &str,
    relayed: &str,
    label: &str,
) {
    let list = c.list_matches(s, request).await.unwrap();
    let found = |id: &str| list.matches.iter().find(|m| m.match_id == id).unwrap();
    let (auth, rel) = (found(authoritative), found(relayed));
    assert!(auth.authoritative && auth.label.as_deref() == Some(label));
    assert!(auth.tick_rate > 0 && !auth.handler_name.is_empty());
    assert!(!rel.authoritative && rel.label.is_none());
    assert_eq!(
        (rel.tick_rate, rel.handler_name.as_str(), rel.size),
        (0, "", 3)
    );
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn label_and_query_filters() {
    let c = client();
    let s = device_session(&c).await;
    let tag = tag();
    let (duo_label, solo_label) = (json_label(&tag, "duo"), json_label(&tag, "solo"));
    let duo = auth_match(&c, &s, &duo_label).await;
    let solo = auth_match(&c, &s, &solo_label).await;

    lists_exactly(&c, &s, request(&in_group(&tag)), &[&duo, &solo]).await;
    let exact = ListMatchesRequest {
        label: Some(duo_label.clone()),
        ..NO_FILTER
    };
    lists_exactly(&c, &s, exact, &[&duo]).await;
    let prefix = ListMatchesRequest {
        label: Some(format!("{{\"mode\":\"duo\",\"tag\":\"{tag}")),
        ..NO_FILTER
    };
    lists_exactly(&c, &s, prefix, &[]).await;
    let mode = |sign: &str| request(&format!("{} {sign}label.mode:duo", in_group(&tag)));
    lists_exactly(&c, &s, mode("+"), &[&duo]).await;
    lists_exactly(&c, &s, mode("-"), &[&solo]).await;
    lists_exactly(&c, &s, request("+("), &[]).await;
    // A query wins: the label next to it is ignored.
    let both = ListMatchesRequest {
        label: Some(solo_label),
        ..request(&in_group(&tag))
    };
    lists_exactly(&c, &s, both, &[&duo, &solo]).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn label_and_query_need_authoritative_matches() {
    let c = client();
    let s = device_session(&c).await;
    let relayed = |label: Option<&str>, query: Option<&str>| ListMatchesRequest {
        authoritative: Some(false),
        label: label.map(str::to_owned),
        query: query.map(str::to_owned),
        ..NO_FILTER
    };

    for label in ["x", ""] {
        let result = c.list_matches(&s, relayed(Some(label), None)).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, LABEL_RELAYED);
    }
    let result = c.list_matches(&s, relayed(None, Some("+label.a:b"))).await;
    assert_api_error_message(result, 400, GrpcCode::InvalidArgument, QUERY_RELAYED);
    c.list_matches(&s, relayed(None, None)).await.unwrap();
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn limit_defaults_to_ten_and_ranges_one_to_a_hundred() {
    let c = client();
    let s = device_session(&c).await;
    let tag = tag();
    let mut ids = Vec::new();
    for _ in 0..12 {
        ids.push(auth_match(&c, &s, &json_label(&tag, "duo")).await);
    }
    let page = |limit: Option<i32>| ListMatchesRequest {
        limit,
        query: Some(in_group(&tag)),
        ..NO_FILTER
    };

    lists_all(&c, &s, page(Some(100)), &ids.iter().collect::<Vec<_>>()).await;
    for (limit, want) in [(None, 10), (Some(1), 1), (Some(12), 12), (Some(100), 12)] {
        let list = c.list_matches(&s, page(limit)).await.unwrap();
        assert_eq!(list.matches.len(), want, "limit {limit:?}");
    }
    for limit in [0, -1, 101, 1000] {
        let result = c.list_matches(&s, page(Some(limit))).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, LIMIT);
    }
}

/// A request for the group `tag` with the given size bounds.
fn sized(tag: &str, min: Option<i32>, max: Option<i32>) -> ListMatchesRequest {
    ListMatchesRequest {
        min_size: min,
        max_size: max,
        ..request(&in_group(tag))
    }
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn size_filters_bound_the_player_count() {
    let c = client();
    let (_c1, s, first) = connected_socket(Protocol::Protobuf).await;
    let (_c2, _s2, second) = connected_socket(Protocol::Protobuf).await;
    let tag = tag();
    let label = json_label(&tag, "duo");
    let (empty, one, two) = (
        auth_match(&c, &s, &label).await,
        auth_match(&c, &s, &label).await,
        auth_match(&c, &s, &label).await,
    );
    first.join_match(&one, HashMap::new()).await.unwrap();
    first.join_match(&two, HashMap::new()).await.unwrap();
    second.join_match(&two, HashMap::new()).await.unwrap();

    lists_exactly(&c, &s, sized(&tag, None, None), &[&empty, &one, &two]).await;
    lists_exactly(&c, &s, sized(&tag, Some(1), None), &[&one, &two]).await;
    lists_exactly(&c, &s, sized(&tag, None, Some(1)), &[&empty, &one]).await;
    lists_exactly(&c, &s, sized(&tag, Some(1), Some(1)), &[&one]).await;
    lists_exactly(&c, &s, sized(&tag, Some(0), Some(0)), &[&empty]).await;
    lists_exactly(&c, &s, sized(&tag, Some(2), None), &[&two]).await;
    lists_exactly(&c, &s, sized(&tag, Some(3), None), &[]).await;
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn size_filters_apply_to_relayed_matches() {
    let c = client();
    let (_c1, s, first) = connected_socket(Protocol::Protobuf).await;
    let (_c2, _s2, second) = connected_socket(Protocol::Protobuf).await;
    let relayed = first.create_match("").await.unwrap().match_id;
    second.join_match(&relayed, HashMap::new()).await.unwrap();
    let bounds = |min, max| ListMatchesRequest {
        authoritative: Some(false),
        min_size: min,
        max_size: max,
        limit: Some(100),
        ..NO_FILTER
    };

    lists_all(&c, &s, bounds(Some(2), Some(2)), &[&relayed]).await;
    let at_most_one = c.list_matches(&s, bounds(None, Some(1))).await.unwrap();
    assert!(at_most_one.matches.iter().all(|m| m.match_id != relayed));
    let at_least_three = c.list_matches(&s, bounds(Some(3), None)).await.unwrap();
    assert!(at_least_three.matches.iter().all(|m| m.match_id != relayed));
}

#[tokio::test]
#[ignore = "needs Nakama server: cargo xtask itest"]
async fn bad_size_bounds_are_rejected() {
    let c = client();
    let s = device_session(&c).await;
    let cases = [
        (Some(-1), None, MIN_NEGATIVE),
        (None, Some(-1), MAX_NEGATIVE),
        (Some(3), Some(1), MAX_BELOW_MIN),
    ];

    for (min, max, message) in cases {
        let result = c.list_matches(&s, sized("x", min, max)).await;
        assert_api_error_message(result, 400, GrpcCode::InvalidArgument, message);
    }
}
