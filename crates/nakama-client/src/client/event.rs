//! Events and matchmaker stats (REST).

use super::Client;
use super::refresh::{bearer_call, bearer_call_unit};
use super::request::NO_BODY;
use crate::{Error, Session, api, routes};
use std::future::Future;

impl Client {
    /// Sends an analytics event for the session user.
    ///
    /// The request carries every proto field: `name`, `properties`,
    /// `timestamp` and `external`. A `timestamp` of `None` is left out of the
    /// body. From the 3.42 source (`server/api_event.go:28-75`), the REST
    /// handler never reads or fills in the timestamp: a `None` reaches the
    /// server's event handler, if one is registered, unset. It checks neither
    /// `name` nor `timestamp`, so the server accepts the event
    /// (`event_is_accepted`). `properties` are user data and are sent as
    /// given.
    ///
    /// `external` has no effect. Nakama 3.42 marks every event that comes in
    /// over the client API as external (from the 3.42 source,
    /// `server/api_event.go:54`, `in.External = true`), whatever the request
    /// says.
    ///
    /// Pinned against Nakama 3.42 (`tests/event_and_matches.rs::event_is_accepted`):
    /// - An event with a name and properties, one with a `timestamp`, one
    ///   with `external` set and an empty `Event` (an empty `name`) all
    ///   resolve to `()`. The server does not reject an empty `name`.
    ///
    /// The test server has no event handler, so no test can see what the
    /// server does with an accepted event.
    ///
    /// nakama-cpp has no counterpart.
    pub fn event(
        &self,
        session: &Session,
        event: api::Event,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            let route = &routes::EVENT;
            bearer_call_unit(&inner, route, &[], Some(&event), &session).await
        })
    }

    /// Reads the matchmaker's statistics: how many tickets it handled, the
    /// creation time of the oldest, and when recent tickets were created and
    /// completed.
    ///
    /// The reply has `ticket_count` (a number), `oldest_ticket_create_time`
    /// and `completions`, each with a `create_time` and a `complete_time`
    /// (RFC 3339 timestamps). A field the server leaves out reads as 0, `None`
    /// and an empty list.
    ///
    /// Pinned against Nakama 3.42
    /// (`tests/event_and_matches.rs::matchmaker_stats_answer`), after two
    /// users have been matched: every field the server sends has the type
    /// above, and every completion has both of its times with `complete_time`
    /// not before `create_time`. No count is pinned: the numbers depend on
    /// every client that matchmakes on the server, and a test cannot know
    /// that the reply already holds its own tickets.
    ///
    /// Seen on a freshly started test server, and not asserted by a test
    /// because the shared test server's other tests matchmake: with no
    /// matchmaking history the reply is `{}`, and it stayed `{}` while one
    /// and two tickets were waiting. The reply is a stored snapshot, not a
    /// live count: `GetStats` returns the last value `SetStats` stored (from
    /// the 3.42 source, `server/matchmaker.go:1220-1229`).
    ///
    /// nakama-cpp has no counterpart.
    pub fn get_matchmaker_stats(
        &self,
        session: &Session,
    ) -> impl Future<Output = Result<api::MatchmakerStats, Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            bearer_call(
                &inner,
                &routes::GET_MATCHMAKER_STATS,
                &[],
                NO_BODY,
                &session,
            )
            .await
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use crate::api;
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body};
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
    async fn event_posts_the_struct() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();
        let event = api::Event {
            name: "level_up".into(),
            properties: [("level".to_owned(), "3".to_owned())].into(),
            ..Default::default()
        };

        client(&fake).event(&session, event).await.unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Post);
        assert!(request.url.ends_with("/v2/event"), "{}", request.url);
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert_eq!(
            json_body(request),
            json!({"name": "level_up", "properties": {"level": "3"}})
        );
    }

    #[tokio::test]
    async fn event_sends_the_timestamp_and_external_flag() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let event = api::Event {
            name: "e".into(),
            timestamp: Some(pbjson_types::Timestamp {
                seconds: 1_700_000_000,
                nanos: 0,
            }),
            external: true,
            ..Default::default()
        };

        client(&fake).event(&session(), event).await.unwrap();

        let body = json_body(&fake.requests()[0]);
        assert_eq!(body["timestamp"], json!("2023-11-14T22:13:20+00:00"));
        assert_eq!(body["external"], json!(true));
    }

    #[tokio::test]
    async fn get_matchmaker_stats_gets() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({"ticket_count": 2})));
        let session = session();

        let stats = client(&fake).get_matchmaker_stats(&session).await.unwrap();

        let request = &fake.requests()[0];
        assert_eq!(request.method, HttpMethod::Get);
        assert!(
            request.url.ends_with("/v2/matchmaker/stats"),
            "{}",
            request.url
        );
        assert_eq!(
            header(request, "Authorization"),
            Some(bearer(&session).as_str())
        );
        assert!(request.body.is_none());
        assert_eq!(stats.ticket_count, 2);
    }
}
