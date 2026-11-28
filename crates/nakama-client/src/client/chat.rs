//! Channel message history (REST).

use super::Client;
use super::refresh::bearer_call_at;
use super::request::{NO_BODY, expand_path};
use crate::{Error, Session, api, routes};
use std::future::Future;

impl Client {
    /// Lists the persisted messages of a channel, a page at a time.
    ///
    /// `channel_id` is a channel's id, such as `Channel.id`, and is
    /// percent-encoded into the path. Any user can list a room's history
    /// without joining the room; a group's history is open only to its
    /// members and a direct message's only to its two users. A channel id
    /// that contains `/` gets 404 `NotFound` because Nakama 3.42 decodes the
    /// path before routing it: a room whose name contains `/` has no
    /// listable history. Only the server's rules apply to the other
    /// arguments:
    /// - `limit`: `None` returns **one** message, not a default page; the
    ///   server accepts 1 to 100.
    /// - `forward`: `None` lists oldest first; `Some(false)` lists newest
    ///   first.
    /// - `cursor`: the `next_cursor` or `prev_cursor` of an earlier page. Reuse
    ///   it with the same `forward` value it came from.
    ///
    /// Only persisted messages are listed. Messages sent with
    /// `persistence: false` are never returned.
    ///
    /// History returns each message's `content` as the server re-serialised
    /// it: the JSON is normalised, so a sent `{"msg":"hi"}` comes back as
    /// `{"msg": "hi"}`. Realtime events carry the bytes as sent. Compare
    /// message ids, not content strings.
    ///
    /// nakama-cpp: `listChannelMessages`.
    pub fn list_channel_messages(
        &self,
        session: &Session,
        channel_id: &str,
        limit: Option<i32>,
        forward: Option<bool>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::ChannelMessageList, Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(
            routes::LIST_CHANNEL_MESSAGES.path,
            &[("channelId", channel_id)],
        );
        let mut query: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit", limit.to_string()));
        }
        if let Some(forward) = forward {
            query.push(("forward", forward.to_string()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor.to_owned()));
        }
        self.run(move |inner| async move {
            let route = &routes::LIST_CHANNEL_MESSAGES;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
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
    async fn list_channel_messages_sends_path_and_query() {
        let body = json!({"messages": [{"message_id": "m1"}], "next_cursor": "n"});
        let fake = FakeHttpTransport::new(move |_| json_response(200, body.clone()));
        let session = session();

        let list = client(&fake)
            .list_channel_messages(&session, "2...my room", Some(10), Some(false), Some("c1"))
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert!(
            request
                .url
                .ends_with("/v2/channel/2...my%20room?limit=10&forward=false&cursor=c1"),
            "got {}",
            request.url
        );
        assert_eq!(list.messages[0].message_id, "m1");
        assert_eq!(list.next_cursor, "n");
    }

    #[tokio::test]
    async fn list_channel_messages_sends_no_query_for_none() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .list_channel_messages(&session(), "2...lobby", None, None, None)
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/channel/2...lobby"), "got {url}");
        assert!(!url.contains('?'), "got {url}");
    }
}
