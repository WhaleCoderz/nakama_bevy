//! Group lifecycle endpoints: create, update, delete, join, leave and list.

use super::Client;
use super::query::Query;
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
    /// The creator is the first member, so the new group's `edge_count` is 1.
    /// Checked against Nakama 3.42:
    /// - an empty `name` is refused with 400 `InvalidArgument` `Group name
    ///   must be set.`, and a `name` another group has with 409
    ///   `AlreadyExists` `Group name is in use.`;
    /// - a `max_count` of 0 means the server default of 100, and a negative
    ///   one is refused with 400 `Group max count must be >= 1 when set.`.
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
    /// The proto has no `max_count`, so it cannot be changed.
    ///
    /// Checked against Nakama 3.42:
    /// - only a superadmin or an admin of the group may update it. Anyone
    ///   else, and any unknown group (a well-formed id of no group, or the nil
    ///   id), gets 404 `Group not found or you're not allowed to update.`;
    /// - an update with no field set is refused with 400 `Specify at least
    ///   one field to update.`;
    /// - a `name` another group has is refused with 400 `Group name is in
    ///   use.` (create answers 409 for the same fault);
    /// - an empty `name` or `lang_tag` is refused with 400, and an empty
    ///   `description` is applied;
    /// - an empty `group_id` is sent as it is, and the server answers 400
    ///   `Group ID must be set.`, so the client does not check it. A
    ///   malformed one gets 400 `Group ID must be a valid ID.`.
    ///
    /// nakama-cpp: `updateGroup`.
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
    /// Only a superadmin may delete it, any superadmin of the group and not
    /// only its creator (3.42 `core_group.go`). An admin, a member, an
    /// outsider, an unknown group and an already deleted group all get 400
    /// `Group not found or you're not allowed to delete.` (an
    /// `InvalidArgument`, not a not-found). After a delete the group is gone
    /// from [`Client::list_groups`] and from its members' lists, and joining
    /// it gets 404. An empty `group_id` gets 400 `Group ID must be set.`
    /// (checked against Nakama 3.42).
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
    /// Checked against Nakama 3.42:
    /// - in an open group the user becomes a member at once. In a closed
    ///   group the user becomes a join request, which an admin accepts with
    ///   [`Client::add_group_users`] or rejects with
    ///   [`Client::kick_group_users`];
    /// - joining again, or joining a group one created, is accepted and
    ///   changes nothing;
    /// - a banned user's join is accepted and changes nothing: the user stays
    ///   out, with no error;
    /// - a group at its `max_count` members is refused with 400
    ///   `Group is full.`, whether it is open or not;
    /// - an unknown group (a well-formed id of no group, or the nil id) gets
    ///   404 `Group not found.`, and a malformed id gets 400
    ///   `Group ID must be a valid ID.`;
    /// - an empty `group_id` makes the path `/v2/group//join`, which the
    ///   server answers with a 301 redirect to the cleaned path. The client
    ///   does not follow it, so the call fails with `Error::Api` 301.
    ///
    /// nakama-cpp: `joinGroup`.
    pub fn join_group(
        &self,
        session: &Session,
        group_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.group_call(&routes::JOIN_GROUP, group_id, session)
    }

    /// Leaves a group, or withdraws a join request.
    ///
    /// Checked against Nakama 3.42:
    /// - leaving a group one is not in is accepted and changes nothing;
    /// - the last superadmin cannot leave while other members remain: 400
    ///   `Cannot leave group when you are the last superadmin.`;
    /// - when the last member leaves, the group is no longer listed.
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
    /// The whole [`api::ListGroupsRequest`] is the query. `name` filters by
    /// name, `lang_tag` by language, `members` by member count, and `open` by
    /// whether the group is open. `cursor` is the `cursor` of an earlier
    /// page. A `None` and an empty `name`, `lang_tag` or `cursor` send no key.
    /// The keys go in the order `name`, `lang_tag`, `members`, `open`,
    /// `limit`, `cursor`.
    ///
    /// Checked against Nakama 3.42:
    /// - an empty `name` or `lang_tag` means no filter: the server answers a
    ///   request that sends either key empty like one that leaves it out.
    ///   This method sends no key for them;
    /// - `name` cannot be combined with `lang_tag`, `members` or `open`: 400
    ///   `name filter cannot be combined with any other filter`. The other
    ///   three combine (but see the paging caveat below);
    /// - `name` matches the whole name, ignoring case (`ILIKE`). Beyond
    ///   ASCII that depends on the database locale: the test server's
    ///   PostgreSQL with `en_US.utf8` finds `Clã` with `"CLÃ"`, and a C
    ///   collation or CockroachDB may not. `%` matches any run of characters
    ///   and `_` any one character (`"Cl_"` finds `Clã`), in the middle of
    ///   `name` too, and leading `%` and spaces are dropped. Accents are not
    ///   folded: `"Cla"` does not find `Clã`;
    /// - `members` is a maximum: it keeps groups with at most that many
    ///   members, so `Some(1)` finds a group with only its creator;
    /// - `limit` is 1 to 100, and anything else is refused with 400
    ///   `Invalid limit - limit must be between 1 and 100.`. With `None` a
    ///   page holds **one** group. Unlike the member lists, the page size
    ///   defaults to 1;
    /// - the order depends on the filters. Only the `name` filter lists in
    ///   name order. With no filter, groups come by update time, member
    ///   count and id, and the other combinations order by role, language,
    ///   member count or update time and id, some of them descending
    ///   (`core_group.go:1725-1848`). The `cursor` of the last page is empty;
    /// - a `cursor` the server did not issue gets 500 `Internal`
    ///   `Error while trying to list groups.`.
    ///
    /// **Paging can lose or repeat groups in Nakama 3.42** when `open` and
    /// `lang_tag` are set and `members` is not: the cursor clause of that
    /// combination does not match its `ORDER BY` (`core_group.go:1745-1762`),
    /// so the next page can skip or repeat groups. Read one page with `limit`
    /// up to 100, or set `members` too. The other combinations page
    /// completely.
    ///
    /// nakama-cpp: `listGroups` (which has no `lang_tag`, `members` or
    /// `open`).
    pub fn list_groups(
        &self,
        session: &Session,
        request: api::ListGroupsRequest,
    ) -> impl Future<Output = Result<api::GroupList, Error>> + Send + use<> {
        let session = session.clone();
        let query = Query::new()
            .text("name", &request.name)
            .text("lang_tag", &request.lang_tag)
            .optional("members", request.members)
            .optional("open", request.open)
            .optional("limit", request.limit)
            .text("cursor", &request.cursor)
            .into_pairs();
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
        let request = api::ListGroupsRequest {
            name: "Clã%".to_owned(),
            lang_tag: "pt".to_owned(),
            members: Some(5),
            open: Some(false),
            limit: Some(10),
            cursor: "c1".to_owned(),
        };

        let list = client(&fake).list_groups(&session, request).await.unwrap();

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
    async fn list_groups_sends_no_query_for_default() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .list_groups(&session(), Default::default())
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/group"), "got {url}");
        assert!(!url.contains('?'), "got {url}");
    }

    #[tokio::test]
    async fn list_groups_sends_zero_and_false() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let request = api::ListGroupsRequest {
            members: Some(0),
            open: Some(false),
            ..Default::default()
        };

        client(&fake)
            .list_groups(&session(), request)
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/group?members=0&open=false"), "got {url}");
    }
}
