//! Realtime RPC, status and notification requests.

use super::Socket;
use super::matches::unexpected;
use crate::realtime::{self, envelope::Message};
use crate::{Error, api};
use std::future::Future;

impl Socket {
    /// Calls the server function `id` with a JSON `payload` and returns its
    /// result.
    ///
    /// Empty strings stay unset. `http_key` is only used when the function
    /// runs as a non-client HTTP request, so it is usually empty here.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::rpc`.
    pub fn rpc(
        &self,
        id: &str,
        payload: &str,
        http_key: &str,
    ) -> impl Future<Output = Result<api::Rpc, Error>> + Send + use<> {
        let reply = self.request(Message::Rpc(api::Rpc {
            id: id.to_owned(),
            payload: payload.to_owned(),
            http_key: http_key.to_owned(),
        }));
        async move {
            match reply.await?.message {
                Some(Message::Rpc(result)) => Ok(result),
                other => Err(unexpected("Rpc", other)),
            }
        }
    }

    /// Follows the users `user_ids` and `usernames`, returning the presences
    /// of those who are online.
    ///
    /// Later changes arrive as [`RealtimeEvent::StatusPresence`].
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::followUsers`.
    ///
    /// [`RealtimeEvent::StatusPresence`]: super::RealtimeEvent::StatusPresence
    pub fn follow_users(
        &self,
        user_ids: &[&str],
        usernames: &[&str],
    ) -> impl Future<Output = Result<realtime::Status, Error>> + Send + use<> {
        let reply = self.request(Message::StatusFollow(realtime::StatusFollow {
            user_ids: user_ids.iter().map(|id| (*id).to_owned()).collect(),
            usernames: usernames.iter().map(|name| (*name).to_owned()).collect(),
        }));
        async move {
            match reply.await?.message {
                Some(Message::Status(status)) => Ok(status),
                other => Err(unexpected("Status", other)),
            }
        }
    }

    /// Stops following the users `user_ids`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::unfollowUsers`.
    pub fn unfollow_users(
        &self,
        user_ids: &[&str],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::StatusUnfollow(realtime::StatusUnfollow {
            user_ids: user_ids.iter().map(|id| (*id).to_owned()).collect(),
        }));
        async move { reply.await.map(drop) }
    }

    /// Sets the user's own status; `None` makes the user appear offline.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::updateStatus`.
    pub fn update_status(
        &self,
        status: Option<&str>,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::StatusUpdate(realtime::StatusUpdate {
            status: status.map(|value| pbjson_types::StringValue {
                value: value.to_owned(),
            }),
        }));
        async move { reply.await.map(drop) }
    }
}

#[cfg(test)]
#[path = "social_tests.rs"]
mod tests;
