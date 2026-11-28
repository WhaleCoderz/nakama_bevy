//! Group lifecycle endpoints: create, update, delete, join, leave and list.

use super::Client;
use super::refresh::{bearer_call, bearer_call_unit_at};
use super::request::{NO_BODY, expand_path};
use crate::routes::Route;
use crate::{Error, Session, api, routes};
use std::future::Future;

impl Client {
    /// Sends a bearer request to a route with a `{groupId}` path parameter.
    /// It has no body and returns nothing.
    fn group_call(
        &self,
        route: &'static Route,
        group_id: &str,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(route.path, &[("groupId", group_id)]);
        self.run(move |inner| async move {
            bearer_call_unit_at(&inner, route, &path?, &[], NO_BODY, &session).await
        })
    }

    /// Creates a group with the user of `session` as its superadmin.
    ///
    /// The whole [`api::CreateGroupRequest`] is the body, and its fields
    /// are the proto's: `name`, `description`, `lang_tag`, `avatar_url`,
    /// `open` and `max_count`. Fields left at their default are not sent.
    ///
    /// nakama-cpp: `createGroup`.
    pub fn create_group(
        &self,
        session: &Session,
        group: api::CreateGroupRequest,
    ) -> impl Future<Output = Result<api::Group, Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            let route = &routes::CREATE_GROUP;
            bearer_call(&inner, route, &[], Some(&group), &session).await
        })
    }

    /// Updates a group. The group is `update.group_id`, which is
    /// percent-encoded into the path, and the whole [`api::UpdateGroupRequest`]
    /// is the body. A field left as `None` is not sent and is not changed.
    ///
    /// nakama-cpp: `updateGroup` (which has no `lang_tag`).
    pub fn update_group(
        &self,
        session: &Session,
        update: api::UpdateGroupRequest,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(
            routes::UPDATE_GROUP.path,
            &[("groupId", update.group_id.as_str())],
        );
        self.run(move |inner| async move {
            let route = &routes::UPDATE_GROUP;
            bearer_call_unit_at(&inner, route, &path?, &[], Some(&update), &session).await
        })
    }

    /// Deletes a group.
    ///
    /// nakama-cpp: `deleteGroup`.
    pub fn delete_group(
        &self,
        session: &Session,
        group_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.group_call(&routes::DELETE_GROUP, group_id, session)
    }

    /// Joins a group, or asks to join it when the group is closed.
    ///
    /// nakama-cpp: `joinGroup`.
    pub fn join_group(
        &self,
        session: &Session,
        group_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.group_call(&routes::JOIN_GROUP, group_id, session)
    }

    /// Leaves a group.
    ///
    /// nakama-cpp: `leaveGroup`.
    pub fn leave_group(
        &self,
        session: &Session,
        group_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.group_call(&routes::LEAVE_GROUP, group_id, session)
    }

    /// Lists groups, a page at a time.
    ///
    /// `name` filters by name (the server treats a trailing `%` as a
    /// wildcard), `lang_tag` by language, `members` by member count, and
    /// `open` by whether the group is open. `None` sends no key. `cursor` is
    /// the `cursor` of an earlier page.
    ///
    /// nakama-cpp: `listGroups` (which has no `lang_tag`, `members` or
    /// `open`).
    #[allow(clippy::too_many_arguments)]
    pub fn list_groups(
        &self,
        session: &Session,
        name: Option<&str>,
        lang_tag: Option<&str>,
        members: Option<i32>,
        open: Option<bool>,
        limit: Option<i32>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::GroupList, Error>> + Send + use<> {
        let session = session.clone();
        let query: Vec<(&str, String)> = [
            ("name", name.map(str::to_owned)),
            ("lang_tag", lang_tag.map(str::to_owned)),
            ("members", members.map(|v| v.to_string())),
            ("open", open.map(|v| v.to_string())),
            ("limit", limit.map(|v| v.to_string())),
            ("cursor", cursor.map(str::to_owned)),
        ]
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key, value)))
        .collect();
        self.run(move |inner| async move {
            bearer_call(&inner, &routes::LIST_GROUPS, &query, NO_BODY, &session).await
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use crate::api;
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body, path};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use serde_json::json;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    #[tokio::test]
    async fn create_group_sends_the_struct() {
        let reply = json!({"id": "g1", "name": "Clã dos Ventos", "open": true});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();
        let request = api::CreateGroupRequest {
            name: "Clã dos Ventos".to_owned(),
            open: true,
            max_count: 10,
            ..Default::default()
        };

        let group = client(&fake).create_group(&session, request).await.unwrap();

        let sent = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(sent.method, HttpMethod::Post);
        assert_eq!(header(sent, "Authorization"), Some(expected.as_str()));
        assert_eq!(path(sent), "/v2/group");
        assert_eq!(
            json_body(sent),
            json!({"name": "Clã dos Ventos", "open": true, "max_count": 10})
        );
        assert_eq!(group.id, "g1");
        assert_eq!(group.open, Some(true));
    }

    #[tokio::test]
    async fn update_group_puts_to_the_encoded_id() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();
        let update = api::UpdateGroupRequest {
            group_id: "g 1".to_owned(),
            description: Some("d".to_owned()),
            open: Some(false),
            ..Default::default()
        };

        client(&fake).update_group(&session, update).await.unwrap();

        let sent = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(sent.method, HttpMethod::Put);
        assert_eq!(header(sent, "Authorization"), Some(expected.as_str()));
        assert!(sent.url.ends_with("/v2/group/g%201"), "got {}", sent.url);
        assert_eq!(
            json_body(sent),
            json!({"group_id": "g 1", "description": "d", "open": false})
        );
    }

    #[tokio::test]
    async fn delete_join_leave_use_their_paths() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();

        client.delete_group(&session, "g1").await.unwrap();
        client.join_group(&session, "g1").await.unwrap();
        client.leave_group(&session, "g1").await.unwrap();

        let requests = fake.requests();
        let expected = format!("Bearer {}", session.token());
        let calls: Vec<_> = requests.iter().map(|r| (r.method, path(r))).collect();
        assert_eq!(
            calls,
            [
                (HttpMethod::Delete, "/v2/group/g1".to_owned()),
                (HttpMethod::Post, "/v2/group/g1/join".to_owned()),
                (HttpMethod::Post, "/v2/group/g1/leave".to_owned()),
            ]
        );
        for request in &requests {
            assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
            assert!(request.body.is_none(), "got {:?}", request.body);
            assert!(!request.url.contains('?'), "got {}", request.url);
        }
    }

    #[tokio::test]
    async fn list_groups_sends_every_filter() {
        let reply = json!({"groups": [{"id": "g1"}], "cursor": "n"});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();

        let list = client(&fake)
            .list_groups(
                &session,
                Some("Clã%"),
                Some("pt"),
                Some(5),
                Some(false),
                Some(10),
                Some("c1"),
            )
            .await
            .unwrap();

        let sent = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(sent.method, HttpMethod::Get);
        assert_eq!(header(sent, "Authorization"), Some(expected.as_str()));
        assert!(
            sent.url.ends_with(
                "/v2/group?name=Cl%C3%A3%25&lang_tag=pt&members=5&open=false&limit=10&cursor=c1"
            ),
            "got {}",
            sent.url
        );
        assert_eq!(list.groups[0].id, "g1");
        assert_eq!(list.cursor, "n");
    }

    #[tokio::test]
    async fn list_groups_sends_no_query_for_none() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .list_groups(&session(), None, None, None, None, None, None)
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/group"), "got {url}");
        assert!(!url.contains('?'), "got {url}");
    }
}
