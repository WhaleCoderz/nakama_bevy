//! Link and unlink endpoints: attach or detach a login identity to or from
//! the account owned by a session.

use super::Client;
use super::auth_social::import_email;
use super::refresh::{bearer_call_unit, credential_call_unit};
use crate::routes::{self, Route};
use crate::{Error, FacebookImport, GameCenterCredentials, Session, api};
use serde::Serialize;
use std::future::Future;

impl Client {
    /// Links a device id to the account of `session`.
    ///
    /// nakama-cpp: `linkDevice`.
    pub fn link_device(
        &self,
        session: &Session,
        id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountDevice {
            id: id.to_owned(),
            ..Default::default()
        };
        self.send_link(&routes::LINK_DEVICE, Vec::new(), body, session)
    }

    /// Unlinks a device id from the account of `session`.
    ///
    /// nakama-cpp: `unlinkDevice`.
    pub fn unlink_device(
        &self,
        session: &Session,
        id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountDevice {
            id: id.to_owned(),
            ..Default::default()
        };
        self.send_link(&routes::UNLINK_DEVICE, Vec::new(), body, session)
    }

    /// Links a custom id to the account of `session`.
    ///
    /// nakama-cpp: `linkCustom`.
    pub fn link_custom(
        &self,
        session: &Session,
        id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountCustom {
            id: id.to_owned(),
            ..Default::default()
        };
        self.send_link(&routes::LINK_CUSTOM, Vec::new(), body, session)
    }

    /// Unlinks a custom id from the account of `session`.
    ///
    /// nakama-cpp: `unlinkCustom`.
    pub fn unlink_custom(
        &self,
        session: &Session,
        id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountCustom {
            id: id.to_owned(),
            ..Default::default()
        };
        self.send_link(&routes::UNLINK_CUSTOM, Vec::new(), body, session)
    }

    /// Links an email and password to the account of `session`.
    ///
    /// nakama-cpp: `linkEmail`.
    pub fn link_email(
        &self,
        session: &Session,
        email: &str,
        password: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountEmail {
            email: email.to_owned(),
            password: password.to_owned(),
            ..Default::default()
        };
        self.send_link(&routes::LINK_EMAIL, Vec::new(), body, session)
    }

    /// Unlinks an email and password from the account of `session`. Nakama ignores the password when unlinking.
    ///
    /// nakama-cpp: `unlinkEmail`.
    pub fn unlink_email(
        &self,
        session: &Session,
        email: &str,
        password: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountEmail {
            email: email.to_owned(),
            password: password.to_owned(),
            ..Default::default()
        };
        self.send_link(&routes::UNLINK_EMAIL, Vec::new(), body, session)
    }

    /// Links an Apple ID token to the account of `session`. With
    /// `import_email`, the server stores the email from the token, if it has
    /// one and the account has no email yet.
    ///
    /// nakama-cpp: `linkApple`, which has no `import_email` and so always
    /// imports the email.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link_apple(
        &self,
        session: &Session,
        token: &str,
        import_email: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountApple {
            token: token.to_owned(),
            ..Default::default()
        };
        let query = vec![self::import_email(import_email)];
        self.send_credential_link(&routes::LINK_APPLE, query, body, session)
    }

    /// Unlinks an Apple ID token from the account of `session`.
    ///
    /// nakama-cpp: `unlinkApple`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink_apple(
        &self,
        session: &Session,
        token: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountApple {
            token: token.to_owned(),
            ..Default::default()
        };
        self.send_credential_link(&routes::UNLINK_APPLE, Vec::new(), body, session)
    }

    /// Links a Google OAuth token to the account of `session`. With
    /// `import_email`, the server stores the email from Google, if it has one
    /// and the account has no email yet.
    ///
    /// nakama-cpp: `linkGoogle`, which has no `import_email` and so always
    /// imports the email.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link_google(
        &self,
        session: &Session,
        token: &str,
        import_email: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountGoogle {
            token: token.to_owned(),
            ..Default::default()
        };
        let query = vec![self::import_email(import_email)];
        self.send_credential_link(&routes::LINK_GOOGLE, query, body, session)
    }

    /// Unlinks a Google OAuth token from the account of `session`.
    ///
    /// nakama-cpp: `unlinkGoogle`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink_google(
        &self,
        session: &Session,
        token: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountGoogle {
            token: token.to_owned(),
            ..Default::default()
        };
        self.send_credential_link(&routes::UNLINK_GOOGLE, Vec::new(), body, session)
    }

    /// Links a Facebook OAuth token to the account of `session`. `import`
    /// chooses whether the server imports the user's Facebook friends and
    /// email.
    ///
    /// nakama-cpp: `linkFacebook`, which has `importFriends` but no
    /// `import_email`, and so always imports the email.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link_facebook(
        &self,
        session: &Session,
        token: &str,
        import: FacebookImport,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountFacebook {
            token: token.to_owned(),
            ..Default::default()
        };
        let query = import.into_query().to_vec();
        self.send_credential_link(&routes::LINK_FACEBOOK, query, body, session)
    }

    /// Unlinks a Facebook OAuth token from the account of `session`.
    ///
    /// nakama-cpp: `unlinkFacebook`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink_facebook(
        &self,
        session: &Session,
        token: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountFacebook {
            token: token.to_owned(),
            ..Default::default()
        };
        self.send_credential_link(&routes::UNLINK_FACEBOOK, Vec::new(), body, session)
    }

    /// Links the signed player info of a Facebook Instant Game to the account of `session`.
    ///
    /// nakama-cpp has no equivalent.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link_facebook_instant_game(
        &self,
        session: &Session,
        signed_player_info: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountFacebookInstantGame {
            signed_player_info: signed_player_info.to_owned(),
            ..Default::default()
        };
        self.send_credential_link(
            &routes::LINK_FACEBOOK_INSTANT_GAME,
            Vec::new(),
            body,
            session,
        )
    }

    /// Links Apple Game Center credentials to the account of `session`.
    ///
    /// nakama-cpp: `linkGameCenter`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link_game_center(
        &self,
        session: &Session,
        creds: GameCenterCredentials,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = creds.into_account(Default::default());
        self.send_credential_link(&routes::LINK_GAME_CENTER, Vec::new(), body, session)
    }

    /// Unlinks the signed player info of a Facebook Instant Game from the account of `session`.
    ///
    /// nakama-cpp has no equivalent.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink_facebook_instant_game(
        &self,
        session: &Session,
        signed_player_info: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountFacebookInstantGame {
            signed_player_info: signed_player_info.to_owned(),
            ..Default::default()
        };
        self.send_credential_link(
            &routes::UNLINK_FACEBOOK_INSTANT_GAME,
            Vec::new(),
            body,
            session,
        )
    }

    /// Unlinks Apple Game Center credentials from the account of `session`.
    ///
    /// nakama-cpp: `unlinkGameCenter`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink_game_center(
        &self,
        session: &Session,
        creds: GameCenterCredentials,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = creds.into_account(Default::default());
        self.send_credential_link(&routes::UNLINK_GAME_CENTER, Vec::new(), body, session)
    }

    /// Links a Steam token to the account of `session`. With `import_friends`, the server imports the user's Steam friends.
    ///
    /// nakama-cpp: `linkSteam`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link_steam(
        &self,
        session: &Session,
        token: &str,
        import_friends: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::LinkSteamRequest {
            account: Some(api::AccountSteam {
                token: token.to_owned(),
                ..Default::default()
            }),
            sync: Some(pbjson_types::BoolValue {
                value: import_friends,
            }),
        };
        self.send_credential_link(&routes::LINK_STEAM, Vec::new(), body, session)
    }

    /// Unlinks a Steam token from the account of `session`.
    ///
    /// nakama-cpp: `unlinkSteam`.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink_steam(
        &self,
        session: &Session,
        token: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountSteam {
            token: token.to_owned(),
            ..Default::default()
        };
        self.send_credential_link(&routes::UNLINK_STEAM, Vec::new(), body, session)
    }

    /// Links an identity from a provider registered in the server runtime to the account of `session`; `payload` is passed through to the provider function as opaque JSON.
    ///
    /// nakama-cpp has no equivalent.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn link(
        &self,
        session: &Session,
        provider: &str,
        payload: pbjson_types::Struct,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountProvider {
            provider: provider.to_owned(),
            payload: Some(payload),
            ..Default::default()
        };
        self.send_credential_link(&routes::LINK, Vec::new(), body, session)
    }

    /// Unlinks an identity from a provider registered in the server runtime from the account of `session`; `payload` is passed through to the provider function as opaque JSON.
    ///
    /// nakama-cpp has no equivalent.
    ///
    /// A 401 means the server rejected the session or the credential. Unlike
    /// other authenticated calls, this one does not refresh and resend on a 401.
    pub fn unlink(
        &self,
        session: &Session,
        provider: &str,
        payload: pbjson_types::Struct,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let body = api::AccountProvider {
            provider: provider.to_owned(),
            payload: Some(payload),
            ..Default::default()
        };
        self.send_credential_link(&routes::UNLINK, Vec::new(), body, session)
    }

    /// Sends a bearer request that owns all of its data and returns nothing.
    fn send_link<B: Serialize + Send + Sync + 'static>(
        &self,
        route: &'static Route,
        query: Vec<(&'static str, String)>,
        body: B,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<B> {
        let session = session.clone();
        self.run(move |inner| async move {
            bearer_call_unit(&inner, route, &query, Some(&body), &session).await
        })
    }

    /// Like [`Self::send_link`], for routes that verify a third-party
    /// credential: a 401 is returned without refreshing and resending.
    fn send_credential_link<B: Serialize + Send + Sync + 'static>(
        &self,
        route: &'static Route,
        query: Vec<(&'static str, String)>,
        body: B,
        session: &Session,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<B> {
        let session = session.clone();
        self.run(move |inner| async move {
            credential_call_unit(&inner, route, &query, Some(&body), &session).await
        })
    }
}

#[cfg(test)]
mod tests;
