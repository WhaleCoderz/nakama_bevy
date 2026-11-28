//! Realtime party requests: lifecycle, data and updates.
//!
//! Each method builds the proto message with every field, sends it through
//! [`Socket::request`] and unwraps the typed reply. Party ids have the form
//! `{uuid}.{node}`; treat them as opaque. Party errors arrive as
//! [`Error::Realtime`] with `BadInput` and the server's text, for example
//! `party full`. The server's text can quote part of an invalid label, but
//! it never carries party data.
//!
//! [`Error::Realtime`]: crate::Error::Realtime

use super::Socket;
use super::matches::unexpected;
use crate::Error;
use crate::realtime::{self, envelope::Message};
use std::future::Future;

impl Socket {
    /// Creates a party and returns it, with the user as leader.
    ///
    /// `max_size` is 0-256 and the server has no default: **0 makes every
    /// join fail with `Error joining party: party full`**, so always pass
    /// the size you want. `label` is the text of a JSON object of at most
    /// 2048 bytes; an empty label becomes `{}`. `open = true` means joins are
    /// accepted automatically, and `false` means the leader accepts each
    /// one. The proto comment says the opposite; this follows the server.
    /// The server accepts a hidden party with a non-empty label here, but
    /// [`Socket::update_party`] rejects that pair.
    ///
    /// The returned `party_id` is opaque. Failures arrive as
    /// [`Error::Realtime`] with `BadInput`.
    ///
    /// On Nakama 3.42 the creator also receives the party's snapshot as
    /// [`RealtimeEvent::Party`], right after this future resolves, and its
    /// own join as [`RealtimeEvent::PartyPresence`].
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::createParty`, which
    /// takes neither `label` nor `hidden`.
    ///
    /// [`RealtimeEvent::Party`]: super::RealtimeEvent::Party
    /// [`RealtimeEvent::PartyPresence`]: super::RealtimeEvent::PartyPresence
    pub fn create_party(
        &self,
        open: bool,
        max_size: i32,
        label: &str,
        hidden: bool,
    ) -> impl Future<Output = Result<realtime::Party, Error>> + Send + use<> {
        let reply = self.request(Message::PartyCreate(realtime::PartyCreate {
            open,
            max_size,
            label: label.to_owned(),
            hidden,
        }));
        async move {
            match reply.await?.message {
                Some(Message::Party(party)) => Ok(party),
                other => Err(unexpected("Party", other)),
            }
        }
    }

    /// Joins the party `party_id`.
    ///
    /// The future resolves before the party's snapshot arrives. For an open
    /// party the snapshot follows as [`RealtimeEvent::Party`]; for a closed
    /// one the leader must accept the join first. Other members' party data
    /// and presence events can arrive before the snapshot, so a game that
    /// builds its party state from the snapshot must buffer or tolerate
    /// them. Every member also receives its own join as a
    /// [`RealtimeEvent::PartyPresence`], although the snapshot already lists
    /// it, so do not add it twice. Any membership change cancels the party's
    /// matchmaker tickets.
    /// `party_id` is opaque. Joining a full party fails with `Error joining
    /// party: party full`; failures arrive as [`Error::Realtime`] with
    /// `BadInput`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::joinParty`.
    ///
    /// [`RealtimeEvent::Party`]: super::RealtimeEvent::Party
    /// [`RealtimeEvent::PartyPresence`]: super::RealtimeEvent::PartyPresence
    pub fn join_party(
        &self,
        party_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyJoin(realtime::PartyJoin {
            party_id: party_id.to_owned(),
        }));
        async move { reply.await.map(drop) }
    }

    /// Leaves the party `party_id`.
    ///
    /// Leaving a party the user is not in still resolves to `()`. Any
    /// membership change cancels the party's matchmaker tickets. `party_id`
    /// is opaque. Failures arrive as [`Error::Realtime`] with `BadInput`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::leaveParty`.
    pub fn leave_party(
        &self,
        party_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyLeave(realtime::PartyLeave {
            party_id: party_id.to_owned(),
        }));
        async move { reply.await.map(drop) }
    }

    /// Closes the party `party_id` for everyone. Only the leader may.
    ///
    /// Every member, the leader included, receives
    /// [`RealtimeEvent::PartyClose`]. `party_id` is opaque. Failures arrive
    /// as [`Error::Realtime`] with `BadInput`; a member who is not the leader
    /// gets `Error closing party: party leader only`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::closeParty`.
    ///
    /// [`RealtimeEvent::PartyClose`]: super::RealtimeEvent::PartyClose
    pub fn close_party(
        &self,
        party_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyClose(realtime::PartyClose {
            party_id: party_id.to_owned(),
        }));
        async move { reply.await.map(drop) }
    }

    /// Replaces the party's `label`, `open` and `hidden` together. Only the
    /// leader may.
    ///
    /// Every call sets all three, so leaving `open` as `false` closes the
    /// party. The rules of [`Socket::create_party`] apply to each value, and
    /// a hidden party with a non-empty label is rejected with `Error updating
    /// party: party is hidden and label is not empty, invalid operation`,
    /// even though `create_party` accepts one. Every member, the leader
    /// included, receives [`RealtimeEvent::PartyUpdate`]. `party_id` is
    /// opaque. Failures arrive as [`Error::Realtime`] with `BadInput`.
    ///
    /// nakama-cpp has no counterpart.
    ///
    /// [`RealtimeEvent::PartyUpdate`]: super::RealtimeEvent::PartyUpdate
    pub fn update_party(
        &self,
        party_id: &str,
        label: &str,
        open: bool,
        hidden: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyUpdate(realtime::PartyUpdate {
            party_id: party_id.to_owned(),
            label: label.to_owned(),
            open,
            hidden,
        }));
        async move { reply.await.map(drop) }
    }

    /// Sends `data` under `op_code` to every member of the party except the
    /// sender.
    ///
    /// The sender must be a member. Unlike match data, the server
    /// acknowledges it, so the future resolves on the ack and reports
    /// errors such as "party member not found". Members receive
    /// [`RealtimeEvent::PartyData`]. `party_id` is opaque. Failures arrive as
    /// [`Error::Realtime`] with `BadInput`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::sendPartyData`.
    ///
    /// [`RealtimeEvent::PartyData`]: super::RealtimeEvent::PartyData
    pub fn send_party_data(
        &self,
        party_id: &str,
        op_code: i64,
        data: &[u8],
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyDataSend(realtime::PartyDataSend {
            party_id: party_id.to_owned(),
            op_code,
            data: data.to_vec(),
        }));
        async move { reply.await.map(drop) }
    }
}

#[cfg(test)]
#[path = "party_tests.rs"]
mod tests;
