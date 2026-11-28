//! Party listing (REST).

use super::Client;
use super::refresh::bearer_call;
use super::request::NO_BODY;
use crate::{Error, Session, api, routes};
use std::future::Future;

impl Client {
    /// Lists the parties that are not hidden, a page at a time.
    ///
    /// Hidden parties are never listed. The server indexes parties about
    /// once a second (`party.label_update_interval_ms`), so a party created
    /// or updated a moment ago may be missing or stale; poll until a
    /// deadline. Only the server's rules apply to the arguments:
    /// - `limit`: `None` means 10; the server accepts 1 to 100 and answers
    ///   any other value with 400 `InvalidArgument`.
    /// - `open`: `Some(true)` lists only open parties, `Some(false)` only
    ///   closed ones, and `None` both.
    /// - `query`: a Bluge query over the party's label JSON, such as
    ///   `+label.mode:duo`; `None` lists every party.
    /// - `cursor`: the `cursor` of an earlier page, passed back unchanged.
    ///
    /// **A cursor must only be reused with exactly the same `limit`, `open`
    /// and `query` as the call that returned it**, so keep the cursor and
    /// all three filters together. Nakama 3.42 checks this only partly, and a
    /// mismatched or altered cursor can fail the request or disrupt the
    /// server.
    ///
    /// nakama-cpp has no counterpart.
    pub fn list_parties(
        &self,
        session: &Session,
        limit: Option<i32>,
        open: Option<bool>,
        query: Option<&str>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::PartyList, Error>> + Send + use<> {
        let session = session.clone();
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = limit {
            params.push(("limit", limit.to_string()));
        }
        if let Some(open) = open {
            params.push(("open", open.to_string()));
        }
        if let Some(query) = query {
            params.push(("query", query.to_owned()));
        }
        if let Some(cursor) = cursor {
            params.push(("cursor", cursor.to_owned()));
        }
        self.run(move |inner| async move {
            bearer_call(&inner, &routes::LIST_PARTIES, &params, NO_BODY, &session).await
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use crate::client::fixtures::{FAR_FUTURE, client, header};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use serde_json::json;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    #[tokio::test]
    async fn list_parties_sends_every_query_field() {
        let body = json!({"parties": [{"party_id": "p1.nakama", "open": true}], "cursor": "n"});
        let fake = FakeHttpTransport::new(move |_| json_response(200, body.clone()));
        let session = session();

        let list = client(&fake)
            .list_parties(
                &session,
                Some(5),
                Some(true),
                Some("+label.mode:duo"),
                Some("c1"),
            )
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert!(
            request
                .url
                .ends_with("/v2/party?limit=5&open=true&query=%2Blabel.mode%3Aduo&cursor=c1"),
            "got {}",
            request.url
        );
        assert_eq!(list.parties.len(), 1);
        assert_eq!(list.parties[0].party_id, "p1.nakama");
        assert!(list.parties[0].open);
        assert_eq!(list.cursor, "n");
    }

    #[tokio::test]
    async fn list_parties_sends_no_query_for_none() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .list_parties(&session(), None, None, None, None)
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/party"), "got {url}");
        assert!(!url.contains('?'), "got {url}");
    }
}
