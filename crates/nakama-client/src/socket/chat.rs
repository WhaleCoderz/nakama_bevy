//! Realtime chat requests.
//!
//! Each method builds the proto message with every field, sends it through
//! [`Socket::request`] and unwraps the typed reply. Channel messages and
//! presence changes arrive as [`RealtimeEvent::ChannelMessage`] and
//! [`RealtimeEvent::ChannelPresence`].
//!
//! [`RealtimeEvent::ChannelMessage`]: super::RealtimeEvent::ChannelMessage
//! [`RealtimeEvent::ChannelPresence`]: super::RealtimeEvent::ChannelPresence

use super::Socket;
use super::matches::unexpected;
use crate::Error;
use crate::realtime::{self, Envelope, channel_join, envelope::Message};
use pbjson_types::BoolValue;
use std::future::Future;

/// The kind of chat channel to join.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelType {
    /// A named room anyone can join.
    Room,
    /// A private channel between two users.
    DirectMessage,
    /// A channel for the members of a group.
    Group,
}

impl From<ChannelType> for channel_join::Type {
    fn from(kind: ChannelType) -> Self {
        match kind {
            ChannelType::Room => Self::Room,
            ChannelType::DirectMessage => Self::DirectMessage,
            ChannelType::Group => Self::Group,
        }
    }
}

impl Socket {
    /// Joins a chat channel and returns it with its current presences.
    ///
    /// `target` is a room name, a user id for a direct message or a group
    /// id. A room whose name contains `/` works for chat, but its history
    /// cannot be listed (see [`Client::list_channel_messages`]). `None` for
    /// `persistence` or `hidden` leaves the flag unset, which the server
    /// treats as persisted and visible. A hidden member receives messages
    /// but appears in no presence list or presence event.
    ///
    /// The returned `presences` leave out the joiner, but a visible joiner
    /// also receives its own join as a [`RealtimeEvent::ChannelPresence`],
    /// so do not list it twice; a hidden joiner receives none.
    ///
    /// Joining a direct-message channel sends the other user a "wants to
    /// chat" notification if they are not in the channel; it arrives as
    /// [`RealtimeEvent::Notifications`]. Channel ids have the form
    /// `{mode}.{subject}.{subcontext}.{label}`; treat them as opaque.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::joinChat`.
    ///
    /// [`Client::list_channel_messages`]: crate::Client::list_channel_messages
    /// [`RealtimeEvent::ChannelPresence`]: super::RealtimeEvent::ChannelPresence
    /// [`RealtimeEvent::Notifications`]: super::RealtimeEvent::Notifications
    pub fn join_chat(
        &self,
        target: &str,
        channel_type: ChannelType,
        persistence: Option<bool>,
        hidden: Option<bool>,
    ) -> impl Future<Output = Result<realtime::Channel, Error>> + Send + use<> {
        let flag = |value| BoolValue { value };
        let reply = self.request(Message::ChannelJoin(realtime::ChannelJoin {
            target: target.to_owned(),
            r#type: channel_join::Type::from(channel_type) as i32,
            persistence: persistence.map(flag),
            hidden: hidden.map(flag),
        }));
        async move {
            match reply.await?.message {
                Some(Message::Channel(channel)) => Ok(channel),
                other => Err(unexpected("Channel", other)),
            }
        }
    }

    /// Leaves the chat channel `channel_id`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::leaveChat`.
    pub fn leave_chat(
        &self,
        channel_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::ChannelLeave(realtime::ChannelLeave {
            channel_id: channel_id.to_owned(),
        }));
        async move { reply.await.map(drop) }
    }

    /// Sends a message to the joined channel `channel_id`.
    ///
    /// `content` must be the text of a JSON object; the server rejects
    /// anything else with a bad-input error and the client passes it through
    /// unchecked. The sender also receives its own message as
    /// [`RealtimeEvent::ChannelMessage`], so do not render it twice. That
    /// event's `code` is 0 for a new message, 1 for an edit and 2 for a
    /// removal, which carries the content `{}`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::writeChatMessage`.
    ///
    /// [`RealtimeEvent::ChannelMessage`]: super::RealtimeEvent::ChannelMessage
    pub fn write_chat_message(
        &self,
        channel_id: &str,
        content: &str,
    ) -> impl Future<Output = Result<realtime::ChannelMessageAck, Error>> + Send + use<> {
        let reply = self.request(Message::ChannelMessageSend(realtime::ChannelMessageSend {
            channel_id: channel_id.to_owned(),
            content: content.to_owned(),
        }));
        async move { into_ack(reply.await?) }
    }

    /// Replaces the content of the message `message_id` in `channel_id`.
    ///
    /// The same rules as [`Socket::write_chat_message`] apply to `content`.
    /// The edit arrives as a [`RealtimeEvent::ChannelMessage`] with code 1,
    /// the sender's own included. When persisting the edit fails, the
    /// server sends the error and then an ack; the future resolves with the
    /// error and the late ack is ignored.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::updateChatMessage`.
    ///
    /// [`RealtimeEvent::ChannelMessage`]: super::RealtimeEvent::ChannelMessage
    pub fn update_chat_message(
        &self,
        channel_id: &str,
        message_id: &str,
        content: &str,
    ) -> impl Future<Output = Result<realtime::ChannelMessageAck, Error>> + Send + use<> {
        let reply = self.request(Message::ChannelMessageUpdate(
            realtime::ChannelMessageUpdate {
                channel_id: channel_id.to_owned(),
                message_id: message_id.to_owned(),
                content: content.to_owned(),
            },
        ));
        async move { into_ack(reply.await?) }
    }

    /// Removes the message `message_id` from `channel_id`.
    ///
    /// The removal arrives as a [`RealtimeEvent::ChannelMessage`] with code
    /// 2, the sender's own included. As with
    /// [`Socket::update_chat_message`], a persistence failure resolves with
    /// the error and the late ack is ignored.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::removeChatMessage`.
    ///
    /// [`RealtimeEvent::ChannelMessage`]: super::RealtimeEvent::ChannelMessage
    pub fn remove_chat_message(
        &self,
        channel_id: &str,
        message_id: &str,
    ) -> impl Future<Output = Result<realtime::ChannelMessageAck, Error>> + Send + use<> {
        let reply = self.request(Message::ChannelMessageRemove(
            realtime::ChannelMessageRemove {
                channel_id: channel_id.to_owned(),
                message_id: message_id.to_owned(),
            },
        ));
        async move { into_ack(reply.await?) }
    }
}

fn into_ack(reply: Envelope) -> Result<realtime::ChannelMessageAck, Error> {
    match reply.message {
        Some(Message::ChannelMessageAck(ack)) => Ok(ack),
        other => Err(unexpected("ChannelMessageAck", other)),
    }
}

#[cfg(test)]
#[path = "chat_tests.rs"]
mod tests;
