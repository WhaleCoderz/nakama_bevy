//! Group member endpoints: add, kick, ban, promote, demote and list.

use super::Client;
use super::refresh::{bearer_call_at, bearer_call_unit_at};
use super::request::{NO_BODY, expand_path};
use crate::api::group_user_list::group_user;
use crate::api::user_group_list::user_group;
use crate::routes::Route;
use crate::{Error, Session, api, routes};
use std::future::Future;

/// The `limit`, `state` and `cursor` query pairs, in that order. `state` is
/// already the number of the enum value.
fn page_query(
    limit: Option<i32>,
    state: Option<i32>,
    cursor: Option<&str>,
) -> Vec<(&'static str, String)> {
    [
        ("limit", limit.map(|v| v.to_string())),
        ("state", state.map(|v| v.to_string())),
        ("cursor", cursor.map(str::to_owned)),
    ]
    .into_iter()
    .filter_map(|(key, value)| value.map(|value| (key, value)))
    .collect()
}

impl Client {
    /// Sends a bearer member action to a route with a `{groupId}` path
    /// parameter: `user_ids` is the query, there is no body and nothing comes
    /// back.
    fn member_action(
        &self,
        route: &'static Route,
        group_id: &str,
        user_ids: &[&str],
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(route.path, &[("groupId", group_id)]);
        let query: Vec<(&str, String)> = user_ids
            .iter()
            .map(|id| ("user_ids", (*id).to_owned()))
            .collect();
        self.run(move |inner| async move {
            bearer_call_unit_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }

    /// Adds users to a group, or accepts their join requests.
    ///
    /// An empty `user_ids` sends no query key.
    ///
    /// nakama-cpp: `addGroupUsers`.
    pub fn add_group_users(
        &self,
        session: &Session,
        group_id: &str,
        user_ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.member_action(&routes::ADD_GROUP_USERS, group_id, user_ids, session)
    }

    /// Kicks users out of a group, or rejects their join requests.
    ///
    /// An empty `user_ids` sends no query key.
    ///
    /// nakama-cpp: `kickGroupUsers`.
    pub fn kick_group_users(
        &self,
        session: &Session,
        group_id: &str,
        user_ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.member_action(&routes::KICK_GROUP_USERS, group_id, user_ids, session)
    }

    /// Bans users from a group.
    ///
    /// An empty `user_ids` sends no query key.
    ///
    /// nakama-cpp: `banGroupUsers`.
    pub fn ban_group_users(
        &self,
        session: &Session,
        group_id: &str,
        user_ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.member_action(&routes::BAN_GROUP_USERS, group_id, user_ids, session)
    }

    /// Promotes users of a group to a higher role.
    ///
    /// An empty `user_ids` sends no query key.
    ///
    /// nakama-cpp: `promoteGroupUsers`.
    pub fn promote_group_users(
        &self,
        session: &Session,
        group_id: &str,
        user_ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.member_action(&routes::PROMOTE_GROUP_USERS, group_id, user_ids, session)
    }

    /// Demotes users of a group to a lower role.
    ///
    /// An empty `user_ids` sends no query key.
    ///
    /// nakama-cpp: `demoteGroupUsers`.
    pub fn demote_group_users(
        &self,
        session: &Session,
        group_id: &str,
        user_ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.member_action(&routes::DEMOTE_GROUP_USERS, group_id, user_ids, session)
    }

    /// Lists the members of a group, a page at a time.
    ///
    /// `state` keeps only members in that role and is sent as its number;
    /// `None` lists every state. `cursor` is the `cursor` of an earlier page.
    ///
    /// nakama-cpp: `listGroupUsers`.
    pub fn list_group_users(
        &self,
        session: &Session,
        group_id: &str,
        limit: Option<i32>,
        state: Option<group_user::State>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::GroupUserList, Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(routes::LIST_GROUP_USERS.path, &[("groupId", group_id)]);
        let query = page_query(limit, state.map(|s| s as i32), cursor);
        self.run(move |inner| async move {
            let route = &routes::LIST_GROUP_USERS;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }

    /// Lists the groups a user belongs to, a page at a time.
    ///
    /// `state` keeps only groups where the user has that role and is sent as
    /// its number; `None` lists every state. `cursor` is the `cursor` of an
    /// earlier page.
    ///
    /// nakama-cpp: `listUserGroups`.
    pub fn list_user_groups(
        &self,
        session: &Session,
        user_id: &str,
        limit: Option<i32>,
        state: Option<user_group::State>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::UserGroupList, Error>> + Send + use<> {
        let session = session.clone();
        let path = expand_path(routes::LIST_USER_GROUPS.path, &[("userId", user_id)]);
        let query = page_query(limit, state.map(|s| s as i32), cursor);
        self.run(move |inner| async move {
            let route = &routes::LIST_USER_GROUPS;
            bearer_call_at(&inner, route, &path?, &query, NO_BODY, &session).await
        })
    }
}

impl api::group_user_list::GroupUser {
    /// The member's role, or `None` when the server sent none or a value this
    /// client does not know.
    pub fn state(&self) -> Option<group_user::State> {
        group_user::State::try_from(self.state?).ok()
    }
}

impl api::user_group_list::UserGroup {
    /// The user's role in the group, or `None` when the server sent none or a
    /// value this client does not know.
    pub fn state(&self) -> Option<user_group::State> {
        user_group::State::try_from(self.state?).ok()
    }
}

#[cfg(test)]
mod tests {
    use crate::Session;
    use crate::api::group_user_list::{self, group_user};
    use crate::api::user_group_list::{self, user_group};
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
    async fn member_actions_use_their_routes() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();
        let users = ["u1", "u2"];

        client
            .add_group_users(&session, "g1", &users)
            .await
            .unwrap();
        client
            .kick_group_users(&session, "g1", &users)
            .await
            .unwrap();
        client
            .ban_group_users(&session, "g1", &users)
            .await
            .unwrap();
        client
            .promote_group_users(&session, "g1", &users)
            .await
            .unwrap();
        client
            .demote_group_users(&session, "g1", &users)
            .await
            .unwrap();

        let requests = fake.requests();
        let expected = format!("Bearer {}", session.token());
        let actions = ["add", "kick", "ban", "promote", "demote"];
        assert_eq!(requests.len(), actions.len());
        for (request, action) in requests.iter().zip(actions) {
            assert_eq!(request.method, HttpMethod::Post);
            assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
            assert!(request.body.is_none(), "got {:?}", request.body);
            let suffix = format!("/v2/group/g1/{action}?user_ids=u1&user_ids=u2");
            assert!(request.url.ends_with(&suffix), "got {}", request.url);
        }
    }

    #[tokio::test]
    async fn member_action_with_no_users_sends_no_key() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        client(&fake)
            .add_group_users(&session(), "g1", &[])
            .await
            .unwrap();

        let url = &fake.requests()[0].url;
        assert!(url.ends_with("/v2/group/g1/add"), "got {url}");
    }

    #[tokio::test]
    async fn list_group_users_sends_state_number() {
        let reply = json!({"group_users": [{"user": {"id": "u"}, "state": 1}]});
        let fake = FakeHttpTransport::new(move |_| json_response(200, reply.clone()));
        let session = session();

        let list = client(&fake)
            .list_group_users(
                &session,
                "g1",
                Some(20),
                Some(group_user::State::JoinRequest),
                Some("c"),
            )
            .await
            .unwrap();

        let sent = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(sent.method, HttpMethod::Get);
        assert_eq!(header(sent, "Authorization"), Some(expected.as_str()));
        assert!(
            sent.url
                .ends_with("/v2/group/g1/user?limit=20&state=3&cursor=c"),
            "got {}",
            sent.url
        );
        assert_eq!(list.group_users[0].state(), Some(group_user::State::Admin));
    }

    #[tokio::test]
    async fn list_user_groups_encodes_the_user_id() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        client(&fake)
            .list_user_groups(&session, "u/1", None, Some(user_group::State::Member), None)
            .await
            .unwrap();

        let sent = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(sent.method, HttpMethod::Get);
        assert_eq!(header(sent, "Authorization"), Some(expected.as_str()));
        assert!(
            sent.url.ends_with("/v2/user/u%2F1/group?state=2"),
            "got {}",
            sent.url
        );
    }

    #[test]
    fn group_states_are_none_for_absent_or_unknown() {
        let member = |state| group_user_list::GroupUser {
            state,
            ..Default::default()
        };
        let group = |state| user_group_list::UserGroup {
            state,
            ..Default::default()
        };

        assert_eq!(member(None).state(), None);
        assert_eq!(member(Some(7)).state(), None);
        assert_eq!(member(Some(0)).state(), Some(group_user::State::Superadmin));
        assert_eq!(group(None).state(), None);
        assert_eq!(group(Some(7)).state(), None);
        assert_eq!(group(Some(0)).state(), Some(user_group::State::Superadmin));
    }
}
