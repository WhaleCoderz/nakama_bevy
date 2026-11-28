//! Notification endpoints: list and delete stored notifications.

use super::Client;
use super::refresh::{bearer_call, bearer_call_unit};
use super::request::NO_BODY;
use crate::{Error, Session, api, routes};
use std::future::Future;

impl Client {
    /// Lists the stored notifications of the user of `session`, oldest first.
    ///
    /// `limit` is the page size: the server accepts 1 to 100 and answers 400
    /// `InvalidArgument` "Invalid limit - limit must be between 1 and 100."
    /// otherwise. `None` sends no key and the server then returns a single
    /// notification (3.42 `api_notification.go`, confirmed live), so pass a
    /// limit to read more than one.
    ///
    /// `cacheable_cursor` is the `cacheable_cursor` of an earlier list. The
    /// server then returns only the notifications created after the last one
    /// that list returned, so keeping the newest cursor catches up on new
    /// notifications without reading old ones again. The cursor of a page
    /// cut short by `limit` points just after its last item, so the next list
    /// continues where it ended. An empty cursor is the same as none; a
    /// cursor the server did not issue gets 500 `Internal` "Error retrieving
    /// notifications.".
    ///
    /// A friend request stores a notification for the invited user with code
    /// `-2`, the inviter's id as `sender_id`, the subject "`<username>` wants
    /// to add you as a friend" and the content `{"username": "<username>"}`.
    ///
    /// The REST list returns `content` as the database re-serialises it
    /// (`{"username": "x"}`, with a space), while the realtime push of the
    /// same notification carries the compact form (`{"username":"x"}`). Parse
    /// `content` or compare ids, not the text.
    ///
    /// nakama-cpp: `listNotifications`.
    pub fn list_notifications(
        &self,
        session: &Session,
        limit: Option<i32>,
        cacheable_cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::NotificationList, Error>> + Send + use<> {
        let session = session.clone();
        let mut query: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit", limit.to_string()));
        }
        if let Some(cursor) = cacheable_cursor {
            query.push(("cacheable_cursor", cursor.to_owned()));
        }
        self.run(move |inner| async move {
            let route = &routes::LIST_NOTIFICATIONS;
            bearer_call(&inner, route, &query, NO_BODY, &session).await
        })
    }

    /// Deletes notifications of the user of `session` by id.
    ///
    /// An empty slice sends no query key and does nothing. Deletion is
    /// idempotent: an id already deleted, a well-formed id that names no
    /// notification, the nil UUID and an id that belongs to another user are
    /// all accepted and change nothing, so success does not prove the
    /// notification existed. An id that is not a UUID fails the whole call,
    /// even next to a real id, which is then kept: 500 `Internal` "Error
    /// while deleting notifications." (the server answers 500, not 400).
    ///
    /// nakama-cpp: `deleteNotifications`.
    pub fn delete_notifications(
        &self,
        session: &Session,
        ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let query: Vec<(&str, String)> = ids.iter().map(|id| ("ids", (*id).to_owned())).collect();
        self.run(move |inner| async move {
            let route = &routes::DELETE_NOTIFICATIONS;
            bearer_call_unit(&inner, route, &query, NO_BODY, &session).await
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
    async fn list_notifications_sends_query() {
        let body = json!({
            "notifications": [{"id": "n1", "code": -2, "persistent": true}],
            "cacheable_cursor": "next",
        });
        let fake = FakeHttpTransport::new(move |_| json_response(200, body.clone()));
        let session = session();

        let list = client(&fake)
            .list_notifications(&session, Some(10), Some("cc"))
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert!(
            request
                .url
                .ends_with("/v2/notification?limit=10&cacheable_cursor=cc"),
            "got {}",
            request.url
        );
        assert_eq!(list.notifications[0].id, "n1");
        assert_eq!(list.notifications[0].code, -2);
        assert!(list.notifications[0].persistent);
        assert_eq!(list.cacheable_cursor, "next");
    }

    #[tokio::test]
    async fn list_notifications_sends_no_query_for_none() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .list_notifications(&session(), None, None)
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/notification"), "got {url}");
    }

    #[tokio::test]
    async fn delete_notifications_sends_ids() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();

        client
            .delete_notifications(&session, &["n1", "n2"])
            .await
            .unwrap();
        client.delete_notifications(&session, &[]).await.unwrap();

        let requests = fake.requests();
        let expected = format!("Bearer {}", session.token());
        assert_eq!(requests[0].method, HttpMethod::Delete);
        assert_eq!(
            header(&requests[0], "Authorization"),
            Some(expected.as_str())
        );
        assert!(
            requests[0].url.ends_with("/v2/notification?ids=n1&ids=n2"),
            "got {}",
            requests[0].url
        );
        assert_eq!(requests[1].method, HttpMethod::Delete);
        assert!(!requests[1].url.contains('?'), "got {}", requests[1].url);
    }
}
