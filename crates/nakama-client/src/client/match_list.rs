//! Match listing (REST).

use super::Client;
use super::query::Query;
use super::refresh::bearer_call;
use super::request::NO_BODY;
use crate::{Error, Session, api, routes};
use std::future::Future;

impl Client {
    /// Lists realtime matches, relayed and authoritative.
    ///
    /// The request carries every proto field. A `None` field sends no key,
    /// and a `Some` always sends one, `Some(0)` and `Some(false)` included.
    /// For each field, `None` means no filter on it (pinned in
    /// `tests/event_and_matches.rs`): `label` `None` and `query` `None` list
    /// matches whatever their label, relayed ones with no label included
    /// (`list_matches_tells_the_kinds_apart`, `size_filters_bound_the_player_count`);
    /// `min_size` `None` has no lower bound, so empty matches are listed, and
    /// `max_size` `None` has no upper bound (`size_filters_bound_the_player_count`);
    /// `authoritative` `None` lists both kinds and `limit` `None` means 10, as
    /// below.
    /// The reply is one page: there is no cursor.
    ///
    /// Pinned against Nakama 3.42 (`tests/event_and_matches.rs`):
    /// - `authoritative`: `None` lists both kinds, `Some(true)` only
    ///   authoritative matches and `Some(false)` only relayed ones
    ///   (`list_matches_tells_the_kinds_apart`). A listed authoritative match
    ///   has `authoritative` set, its label and a positive `tick_rate`. A
    ///   relayed one has no `label`, a `tick_rate` of 0 and an empty
    ///   `handler_name`.
    /// - `limit`: the server accepts 1 to 100. `None` means 10: a request
    ///   over 12 matching matches returned 10, and `Some(1)`, `Some(12)` and
    ///   `Some(100)` returned 1, 12 and 12. `Some(0)`, `Some(-1)`,
    ///   `Some(101)` and `Some(1000)` get 400 `InvalidArgument`
    ///   `Invalid limit - limit must be between 1 and 100.`
    ///   (`limit_defaults_to_ten_and_ranges_one_to_a_hundred`).
    /// - `label` is an exact match on the whole label text: the label of one
    ///   match lists that match, and the start of it lists nothing. `query` is
    ///   a Nakama label query over the JSON fields of a label, such as
    ///   `+label.mode:duo`; one that matches nothing, and the malformed
    ///   `+(`, both give an empty list, not an error. When `query` is set,
    ///   `label` is ignored (`label_and_query_filters`).
    /// - `label` and `query` apply to authoritative matches only. With
    ///   `authoritative` `Some(false)`, a `label`, even an empty one, gets 400
    ///   `InvalidArgument` `Label filtering is not supported for
    ///   non-authoritative matches.`, and a `query` gets 400 `InvalidArgument`
    ///   `Query filtering is not supported for non-authoritative matches.`
    ///   (`label_and_query_need_authoritative_matches`).
    /// - `min_size` and `max_size` bound the number of users in the match,
    ///   both ends included, for authoritative and relayed matches alike:
    ///   with matches of 0, 1 and 2 users, `min_size` 1 lists the last two,
    ///   `max_size` 1 the first two, 1 and 1 the middle one, 0 and 0 the
    ///   first, and `min_size` 3 none
    ///   (`size_filters_bound_the_player_count`,
    ///   `size_filters_apply_to_relayed_matches`). A `min_size` below 0 gets
    ///   400 `InvalidArgument` `Minimum size must be 0 or above.`, a
    ///   `max_size` below 0 gets `Maximum size must be 0 or above.`, and a
    ///   `max_size` below the `min_size` gets `Maximum size must be greater
    ///   than or equal to minimum size when both are specified.`
    ///   (`bad_size_bounds_are_rejected`).
    /// - The listing is built from a search index that catches up a moment
    ///   after a match is created or its player count changes, so a match may
    ///   miss a list that is asked for right away. The tests ask again, for up
    ///   to 15 seconds, until the list holds the ids they expect.
    ///
    /// nakama-cpp: `listMatches`.
    pub fn list_matches(
        &self,
        session: &Session,
        request: api::ListMatchesRequest,
    ) -> impl Future<Output = Result<api::MatchList, Error>> + Send + use<> {
        let session = session.clone();
        let query = Query::new()
            .optional("limit", request.limit)
            .optional("authoritative", request.authoritative)
            .optional("label", request.label)
            .optional("min_size", request.min_size)
            .optional("max_size", request.max_size)
            .optional("query", request.query)
            .into_pairs();
        self.run(move |inner| async move {
            bearer_call(&inner, &routes::LIST_MATCHES, &query, NO_BODY, &session).await
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use crate::api;
    use crate::client::fixtures::{FAR_FUTURE, client, header};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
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
    async fn list_matches_sends_every_filter() {
        let reply = json!({"matches": [{"match_id": "m1", "authoritative": true, "size": 1}]});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();
        let request = api::ListMatchesRequest {
            limit: Some(10),
            authoritative: Some(false),
            label: Some("l".into()),
            min_size: Some(0),
            max_size: Some(4),
            query: Some("+label.mode:duo".into()),
        };

        let list = client(&fake).list_matches(&session, request).await.unwrap();

        let sent = &fake.requests()[0];
        assert_eq!(sent.method, HttpMethod::Get);
        assert!(
            sent.url.ends_with(
                "/v2/match?limit=10&authoritative=false&label=l&min_size=0&max_size=4\
                 &query=%2Blabel.mode%3Aduo"
            ),
            "{}",
            sent.url
        );
        assert_eq!(
            header(sent, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert!(sent.body.is_none());
        assert_eq!(list.matches[0].match_id, "m1");
    }

    #[tokio::test]
    async fn list_matches_sends_an_empty_label_and_query() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let request = api::ListMatchesRequest {
            label: Some(String::new()),
            query: Some(String::new()),
            ..Default::default()
        };

        let list = client(&fake).list_matches(&session(), request);
        list.await.unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/match?label=&query="), "{url}");
    }

    #[tokio::test]
    async fn list_matches_sends_no_key_for_the_defaults() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let list = client(&fake).list_matches(&session(), Default::default());
        list.await.unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/match"), "{url}");
    }
}
