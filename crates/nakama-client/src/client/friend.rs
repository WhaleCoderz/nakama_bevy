//! Friend endpoints: add, block, delete, list and import friends.

use super::Client;
use super::refresh::{bearer_call, bearer_call_unit, credential_call_unit};
use super::request::NO_BODY;
use crate::routes::Route;
use crate::{Error, Session, api, routes};
use std::collections::HashMap;
use std::future::Future;

/// The `ids` and `usernames` query pairs, one per value, in that order.
fn user_query(ids: &[&str], usernames: &[&str]) -> Vec<(&'static str, String)> {
    [("ids", ids), ("usernames", usernames)]
        .into_iter()
        .flat_map(|(key, values)| values.iter().map(move |value| (key, (*value).to_owned())))
        .collect()
}

impl Client {
    /// Sends a bearer friend request that has no body and returns nothing.
    fn friend_call(
        &self,
        route: &'static Route,
        query: Vec<(&'static str, String)>,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let session = session.clone();
        self.run(move |inner| async move {
            bearer_call_unit(&inner, route, &query, NO_BODY, &session).await
        })
    }

    /// Sends a friend import: the credential is the body and `reset` the query.
    fn import_friends<B: serde::Serialize + Send + Sync + 'static>(
        &self,
        route: &'static Route,
        body: B,
        reset: Option<bool>,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<B> {
        let session = session.clone();
        let query: Vec<(&str, String)> = reset
            .map(|reset| ("reset", reset.to_string()))
            .into_iter()
            .collect();
        self.run(move |inner| async move {
            credential_call_unit(&inner, route, &query, Some(&body), &session).await
        })
    }

    /// Adds friends by user id and by username, or accepts their invites.
    ///
    /// Empty slices send no query key. `metadata` is a JSON object string;
    /// `None` sends no key.
    ///
    /// Server rules, as the Nakama 3.42 test server answers:
    /// - A new add is an invite: the caller sees the user as `InviteSent`
    ///   and the user sees the caller as `InviteReceived`. The user accepts
    ///   by adding the caller back, by id or username, and both then see
    ///   `Friend`. Adding someone already invited is accepted and changes
    ///   nothing.
    /// - `metadata` is stored on the caller's side of the friendship, which
    ///   the server re-serialises (`{"source":"test"}` is listed as
    ///   `{"source": "test"}`). The other user's side has `{}`.
    /// - A user who blocked the caller sees no change: the call is accepted
    ///   and the caller's list does not change. A caller who blocked the user
    ///   and adds them keeps them `Blocked`.
    /// - Adding oneself gets 400 `InvalidArgument` "Cannot add self as
    ///   friend."; a malformed id or the nil UUID gets 400 `InvalidArgument`
    ///   "Invalid user ID '...'.". A well-formed id that belongs to no user
    ///   is accepted and ignored, so success does not prove the user exists.
    ///   A request whose only targets are unknown usernames gets 400
    ///   `InvalidArgument` "No valid ID or username was provided.".
    /// - A request that names nobody is accepted and does nothing.
    ///
    /// nakama-cpp: `addFriends` (which has no `metadata`).
    pub fn add_friends(
        &self,
        session: &Session,
        ids: &[&str],
        usernames: &[&str],
        metadata: Option<&str>,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let mut query = user_query(ids, usernames);
        if let Some(metadata) = metadata {
            query.push(("metadata", metadata.to_owned()));
        }
        self.friend_call(&routes::ADD_FRIENDS, query, session)
    }

    /// Blocks users by user id and by username.
    ///
    /// Empty slices send no query key; a request that names nobody is
    /// accepted and does nothing. As with [`Client::add_friends`], a malformed
    /// or nil id gets 400 "Invalid user ID", a well-formed id of no user is
    /// accepted and ignored, and only unknown usernames get 400 "No valid ID
    /// or username was provided.". The caller lists the user as `Blocked`,
    /// and the blocked user loses the relationship: the caller disappears
    /// from the user's list. The blocked user's later adds are accepted and
    /// change nothing.
    ///
    /// nakama-cpp: `blockFriends`.
    pub fn block_friends(
        &self,
        session: &Session,
        ids: &[&str],
        usernames: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.friend_call(&routes::BLOCK_FRIENDS, user_query(ids, usernames), session)
    }

    /// Removes friends, declines invites or unblocks users, by user id and by
    /// username.
    ///
    /// Empty slices send no query key; a request that names nobody is
    /// accepted and does nothing. Deleting a user who is not in the list is
    /// accepted too, including a well-formed id of no user and unknown
    /// usernames (unlike add and block, which reject a request whose only
    /// targets are unknown usernames with 400). A malformed or nil id gets
    /// 400 "Invalid user ID".
    /// Deleting a `Blocked` user removes the entry.
    ///
    /// nakama-cpp: `deleteFriends`.
    pub fn delete_friends(
        &self,
        session: &Session,
        ids: &[&str],
        usernames: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.friend_call(&routes::DELETE_FRIENDS, user_query(ids, usernames), session)
    }

    /// Lists the friends of the user of `session`, a page at a time.
    ///
    /// `state` keeps only friends in that state and is sent as its number;
    /// `None` lists every state. `cursor` is the `cursor` of an earlier page.
    /// The server accepts a `limit` of 1 to 1000; anything else gets 400
    /// `InvalidArgument` "Invalid limit - limit must be between 1 and
    /// 1000.". With `None` a page holds up to 1000 friends (3.42
    /// `api_friend.go`). The last page carries an empty cursor, with no
    /// extra empty page after it. A `cursor` the server did not issue gets
    /// 400 `InvalidArgument` "Cursor is invalid.".
    ///
    /// nakama-cpp: `listFriends`.
    pub fn list_friends(
        &self,
        session: &Session,
        limit: Option<i32>,
        state: Option<api::friend::State>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::FriendList, Error>> + Send + use<> {
        let session = session.clone();
        let mut query: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit", limit.to_string()));
        }
        if let Some(state) = state {
            query.push(("state", (state as i32).to_string()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor.to_owned()));
        }
        self.run(move |inner| async move {
            bearer_call(&inner, &routes::LIST_FRIENDS, &query, NO_BODY, &session).await
        })
    }

    /// Lists the friends of the friends of the user of `session`, a page at a
    /// time.
    ///
    /// Each entry carries the user and, in `referrer`, the id of the friend
    /// of the caller who leads to them. A user reached through two friends is
    /// listed once per referrer (`core_friend.go` loops over the friends and
    /// lists each one's friends). `cursor` is the `cursor` of an earlier
    /// page, empty on the last one.
    ///
    /// The server accepts a `limit` of 1 to 100, not the 1 to 1000 of
    /// [`Client::list_friends`]: anything else gets 400 `InvalidArgument`
    /// "Invalid limit - limit must be between 1 and 100.". With `None` a page
    /// holds up to 10 entries. A `cursor` the server did not issue gets 400
    /// `InvalidArgument` "Cursor is invalid.".
    ///
    /// **Paging loses entries in Nakama 3.42.** Once a cursor is given, the
    /// server processes only the cursor's referrer and skips the entries of
    /// every later referrer, yet the pages still end with an empty cursor
    /// (from the 3.42 source, `core_friend.go:384`; observed live with a
    /// small `limit`). Read one page with `limit` up to 100 instead of
    /// following the cursor.
    ///
    /// nakama-cpp: none.
    pub fn list_friends_of_friends(
        &self,
        session: &Session,
        limit: Option<i32>,
        cursor: Option<&str>,
    ) -> impl Future<Output = Result<api::FriendsOfFriendsList, Error>> + Send + use<> {
        let session = session.clone();
        let mut query: Vec<(&str, String)> = Vec::new();
        if let Some(limit) = limit {
            query.push(("limit", limit.to_string()));
        }
        if let Some(cursor) = cursor {
            query.push(("cursor", cursor.to_owned()));
        }
        self.run(move |inner| async move {
            let route = &routes::LIST_FRIENDS_OF_FRIENDS;
            bearer_call(&inner, route, &query, NO_BODY, &session).await
        })
    }

    /// Imports the Facebook friends of the account `token` belongs to.
    ///
    /// A real import needs a real Facebook user token: the server checks the
    /// token with the Facebook Graph API and has no Facebook configuration
    /// to set. A rejected token gets 401 `Unauthenticated` "Could not
    /// authenticate Facebook profile."; as with the link methods, the client
    /// returns it without refreshing the session and resending.
    ///
    /// `reset: Some(true)` removes every friend and pending invite of the
    /// caller, in both directions, except blocked users, so the import
    /// replaces the list instead of adding to it. The reset runs only after
    /// Facebook accepts the token, in the same transaction, so a rejected
    /// token leaves the friend list as it was (checked live; the reset
    /// itself is from the 3.42 source, `core_authenticate.go`).
    ///
    /// `vars` are sent with the token, but the 3.42 core never reads them.
    /// The Before and After runtime hooks of the server receive the whole
    /// request, `vars` included.
    ///
    /// nakama-cpp: `importFacebookFriends`.
    pub fn import_facebook_friends(
        &self,
        session: &Session,
        token: &str,
        vars: HashMap<String, String>,
        reset: Option<bool>,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountFacebook {
            token: token.to_owned(),
            vars,
        };
        self.import_friends(&routes::IMPORT_FACEBOOK_FRIENDS, body, reset, session)
    }

    /// Imports the Steam friends of the account `token` belongs to.
    ///
    /// The server must be configured for Steam: one without it answers 400
    /// `FailedPrecondition` "Steam authentication is not configured." (the
    /// test server is such a server). A rejected token is a 401, returned
    /// without refreshing the session and resending, as with the link
    /// methods.
    ///
    /// `reset: Some(true)` removes every friend and pending invite of the
    /// caller, in both directions, except blocked users, so the import
    /// replaces the list instead of adding to it. From the 3.42 source
    /// (`core_authenticate.go`), the reset runs only after the Steam lookup
    /// succeeds; a private profile counts as having no friends, so it still
    /// resets.
    ///
    /// `vars` are sent with the token, but the 3.42 core never reads them.
    /// The Before and After runtime hooks of the server receive the whole
    /// request, `vars` included.
    ///
    /// nakama-cpp: none.
    pub fn import_steam_friends(
        &self,
        session: &Session,
        token: &str,
        vars: HashMap<String, String>,
        reset: Option<bool>,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountSteam {
            token: token.to_owned(),
            vars,
        };
        self.import_friends(&routes::IMPORT_STEAM_FRIENDS, body, reset, session)
    }
}

impl api::Friend {
    /// The friendship state, or `None` when the server sent none or a value
    /// this client does not know.
    pub fn state(&self) -> Option<api::friend::State> {
        api::friend::State::try_from(self.state?).ok()
    }
}

#[cfg(test)]
mod tests {
    use crate::client::fixtures::{FAR_FUTURE, client, header, json_body, path};
    use crate::testing::{FakeHttpTransport, fake_jwt, json_response};
    use crate::transport::HttpMethod;
    use crate::{Error, Session, api};
    use serde_json::json;
    use std::collections::HashMap;

    fn session() -> Session {
        let token = fake_jwt("user-1", "bob", FAR_FUTURE, &[]);
        let refresh_token = fake_jwt("user-1", "bob", FAR_FUTURE + 1, &[]);
        Session::restore(&token, &refresh_token).unwrap()
    }

    #[tokio::test]
    async fn add_friends_sends_repeated_keys_and_metadata() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let session = session();

        client(&fake)
            .add_friends(&session, &["a", "b"], &["c"], Some(r#"{"k":1}"#))
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Post);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(request.body, None);
        assert!(
            request
                .url
                .ends_with("/v2/friend?ids=a&ids=b&usernames=c&metadata=%7B%22k%22%3A1%7D"),
            "got {}",
            request.url
        );
    }

    #[tokio::test]
    async fn friend_calls_send_no_key_for_empty_input() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();

        client.add_friends(&session, &[], &[], None).await.unwrap();
        client.block_friends(&session, &[], &[]).await.unwrap();
        client.delete_friends(&session, &[], &[]).await.unwrap();

        let requests = fake.requests();
        let methods: Vec<_> = requests.iter().map(|r| r.method).collect();
        let paths: Vec<_> = requests.iter().map(path).collect();
        assert_eq!(
            methods,
            [HttpMethod::Post, HttpMethod::Post, HttpMethod::Delete]
        );
        assert_eq!(paths, ["/v2/friend", "/v2/friend/block", "/v2/friend"]);
        let expected = format!("Bearer {}", session.token());
        for request in &requests {
            assert!(!request.url.contains('?'), "got {}", request.url);
            assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
            assert_eq!(request.body, None);
        }
    }

    #[tokio::test]
    async fn block_and_delete_send_ids_and_usernames() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();

        client
            .block_friends(&session, &["a", "b"], &["c"])
            .await
            .unwrap();
        client
            .delete_friends(&session, &["d"], &["e"])
            .await
            .unwrap();

        let requests = fake.requests();
        let expected = format!("Bearer {}", session.token());
        assert_eq!(requests[0].method, HttpMethod::Post);
        assert!(
            requests[0]
                .url
                .ends_with("/v2/friend/block?ids=a&ids=b&usernames=c")
        );
        assert_eq!(requests[1].method, HttpMethod::Delete);
        assert!(requests[1].url.ends_with("/v2/friend?ids=d&usernames=e"));
        for request in &requests {
            assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
            assert_eq!(request.body, None);
        }
    }

    #[tokio::test]
    async fn list_friends_sends_state_number() {
        let body = json!({
            "friends": [{"user": {"id": "u2"}, "state": 2}],
            "cursor": "n",
        });
        let fake = FakeHttpTransport::new(move |_| json_response(200, body.clone()));

        let session = session();
        let list = client(&fake)
            .list_friends(
                &session,
                Some(10),
                Some(api::friend::State::InviteSent),
                Some("c1"),
            )
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(request.body, None);
        assert!(
            request
                .url
                .ends_with("/v2/friend?limit=10&state=1&cursor=c1"),
            "got {}",
            request.url
        );
        assert_eq!(list.cursor, "n");
        assert_eq!(
            list.friends[0].state(),
            Some(api::friend::State::InviteReceived)
        );
    }

    #[tokio::test]
    async fn list_friends_of_friends_sends_query() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));

        let session = session();
        client(&fake)
            .list_friends_of_friends(&session, Some(5), Some("c"))
            .await
            .unwrap();

        let request = &fake.requests()[0];
        let expected = format!("Bearer {}", session.token());
        assert_eq!(request.method, HttpMethod::Get);
        assert_eq!(header(request, "Authorization"), Some(expected.as_str()));
        assert_eq!(request.body, None);
        assert!(
            request.url.ends_with("/v2/friend/friends?limit=5&cursor=c"),
            "got {}",
            request.url
        );
    }

    #[tokio::test]
    async fn imports_send_token_in_body_and_reset_in_query() {
        let fake = FakeHttpTransport::new(|_| json_response(200, json!({})));
        let client = client(&fake);
        let session = session();
        let vars = HashMap::from([("k".to_owned(), "v".to_owned())]);

        client
            .import_facebook_friends(&session, "fb-token", vars.clone(), Some(true))
            .await
            .unwrap();
        client
            .import_steam_friends(&session, "steam-token", vars, Some(false))
            .await
            .unwrap();

        let requests = fake.requests();
        let bearer = format!("Bearer {}", session.token());
        assert_eq!(requests[0].method, HttpMethod::Post);
        assert!(requests[0].url.ends_with("/v2/friend/facebook?reset=true"));
        let facebook = json!({"token": "fb-token", "vars": {"k": "v"}});
        assert_eq!(json_body(&requests[0]), facebook);
        assert_eq!(requests[1].method, HttpMethod::Post);
        assert!(requests[1].url.ends_with("/v2/friend/steam?reset=false"));
        let steam = json!({"token": "steam-token", "vars": {"k": "v"}});
        assert_eq!(json_body(&requests[1]), steam);
        for request in &requests {
            assert_eq!(header(request, "Authorization"), Some(bearer.as_str()));
        }
    }

    #[tokio::test]
    async fn import_returns_401_without_refresh_or_resend() {
        let fake = FakeHttpTransport::new(|_| {
            json_response(401, json!({"code": 16, "message": "rejected"}))
        });

        let result = client(&fake)
            .import_facebook_friends(&session(), "t", HashMap::new(), None)
            .await;

        assert!(matches!(result, Err(Error::Api { status: 401, .. })));
        assert_eq!(fake.requests().len(), 1);
    }

    #[test]
    fn friend_state_is_none_for_absent_or_unknown() {
        let friend = |state| api::Friend {
            state,
            ..Default::default()
        };

        assert_eq!(friend(None).state(), None);
        assert_eq!(friend(Some(9)).state(), None);
        assert_eq!(friend(Some(3)).state(), Some(api::friend::State::Blocked));
    }
}
