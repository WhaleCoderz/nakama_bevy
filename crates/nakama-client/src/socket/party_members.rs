//! Realtime party members, join requests and party matchmaking.
//!
//! Each method builds the proto message with every field, sends it through
//! [`Socket::request`] and unwraps the typed reply. Party ids have the form
//! `{uuid}.{node}`; treat them as opaque. Failures arrive as
//! [`Error::Realtime`] with `BadInput` and the server's text, for example
//! `party leader only`. The server's text never carries a presence, label or
//! property.
//!
//! A `presence` argument must carry the member's `user_id`, `session_id` and
//! `username`, as received in the party's presences.
//!
//! [`Error::Realtime`]: crate::Error::Realtime

use super::Socket;
use super::matches::unexpected;
use crate::Error;
use crate::realtime::{self, envelope::Message};
use std::collections::HashMap;
use std::future::Future;

impl Socket {
    /// Makes `presence` the leader of the party `party_id`. Only the leader
    /// may.
    ///
    /// `presence` must carry the member's `user_id`, `session_id` and
    /// `username`, as received in the party's presences; a presence missing
    /// any of them fails with `Invalid presence`. Every member, the old
    /// leader included, receives [`RealtimeEvent::PartyLeader`], and the old
    /// leader loses the leader's rights at once. `party_id` is opaque.
    /// Failures arrive as [`Error::Realtime`] with `BadInput` and the server
    /// text, for example "party leader only".
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::promotePartyMember`.
    ///
    /// [`RealtimeEvent::PartyLeader`]: super::RealtimeEvent::PartyLeader
    pub fn promote_party_member(
        &self,
        party_id: &str,
        presence: &realtime::UserPresence,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyPromote(realtime::PartyPromote {
            party_id: party_id.to_owned(),
            presence: Some(presence.clone()),
        }));
        async move { reply.await.map(drop) }
    }

    /// Accepts the pending join request of `presence`. Only the leader may.
    ///
    /// `presence` must carry the requester's `user_id`, `session_id` and
    /// `username`, as received in the join request; a presence missing any
    /// of them fails with `Invalid presence`. The requester then receives
    /// [`RealtimeEvent::Party`]. Any membership change cancels the party's
    /// matchmaker tickets. `party_id` is opaque. Failures arrive as
    /// [`Error::Realtime`] with `BadInput` and the server text, for example
    /// "party leader only".
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::acceptPartyMember`.
    ///
    /// [`RealtimeEvent::Party`]: super::RealtimeEvent::Party
    pub fn accept_party_member(
        &self,
        party_id: &str,
        presence: &realtime::UserPresence,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyAccept(realtime::PartyAccept {
            party_id: party_id.to_owned(),
            presence: Some(presence.clone()),
        }));
        async move { reply.await.map(drop) }
    }

    /// Kicks the member `presence`, or rejects its pending join request. Only
    /// the leader may.
    ///
    /// `presence` must carry the user's `user_id`, `session_id` and
    /// `username`, as received in the party's presences or the join request;
    /// a presence missing any of them fails with `Invalid presence`. A kicked
    /// member receives [`RealtimeEvent::PartyClose`], and the others a
    /// [`RealtimeEvent::PartyPresence`] leave. Rejecting a pending request is
    /// silent: the requester gets no event. Their [`Socket::join_party`]
    /// already resolved to `()`, so they never see a
    /// [`RealtimeEvent::Party`]. Any membership change cancels the party's
    /// matchmaker tickets. `party_id` is opaque. Failures arrive as
    /// [`Error::Realtime`] with `BadInput` and the server text, for example
    /// "party leader only".
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::removePartyMember`.
    ///
    /// [`RealtimeEvent::Party`]: super::RealtimeEvent::Party
    /// [`RealtimeEvent::PartyClose`]: super::RealtimeEvent::PartyClose
    /// [`RealtimeEvent::PartyPresence`]: super::RealtimeEvent::PartyPresence
    pub fn remove_party_member(
        &self,
        party_id: &str,
        presence: &realtime::UserPresence,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyRemove(realtime::PartyRemove {
            party_id: party_id.to_owned(),
            presence: Some(presence.clone()),
        }));
        async move { reply.await.map(drop) }
    }

    /// Lists the pending join requests of the party `party_id`. Only the
    /// leader may.
    ///
    /// Later requests arrive as [`RealtimeEvent::PartyJoinRequest`].
    /// `party_id` is opaque. Failures arrive as [`Error::Realtime`] with
    /// `BadInput` and the server text, for example "party leader only".
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::listPartyJoinRequests`.
    ///
    /// [`RealtimeEvent::PartyJoinRequest`]: super::RealtimeEvent::PartyJoinRequest
    pub fn list_party_join_requests(
        &self,
        party_id: &str,
    ) -> impl Future<Output = Result<realtime::PartyJoinRequest, Error>> + Send + use<> {
        let reply = self.request(Message::PartyJoinRequestList(
            realtime::PartyJoinRequestList {
                party_id: party_id.to_owned(),
            },
        ));
        async move {
            match reply.await?.message {
                Some(Message::PartyJoinRequest(requests)) => Ok(requests),
                other => Err(unexpected("PartyJoinRequest", other)),
            }
        }
    }

    /// Starts matchmaking for the whole party and returns the ticket that
    /// can cancel it. Only the leader may.
    ///
    /// `min_count` must be at least 2 and `max_count` at least `min_count`.
    /// `count_multiple` must divide both counts. An empty `query` means `*`.
    /// The other members receive the ticket as
    /// [`RealtimeEvent::PartyMatchmakerTicket`]. Any membership change
    /// cancels the party's tickets silently: no member receives an event.
    /// The match arrives as [`RealtimeEvent::MatchmakerMatched`], whose
    /// users each carry the `party_id` of their own party. `party_id` is
    /// opaque.
    /// Failures arrive as [`Error::Realtime`] with `BadInput` and the server
    /// text, for example "party leader only".
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::addMatchmakerParty`.
    /// The parameters follow the order of [`Socket::add_matchmaker`] (counts,
    /// then query), not nakama-cpp's (query, then counts).
    ///
    /// [`RealtimeEvent::MatchmakerMatched`]: super::RealtimeEvent::MatchmakerMatched
    /// [`RealtimeEvent::PartyMatchmakerTicket`]: super::RealtimeEvent::PartyMatchmakerTicket
    #[allow(clippy::too_many_arguments)]
    pub fn add_matchmaker_party(
        &self,
        party_id: &str,
        min_count: i32,
        max_count: i32,
        query: &str,
        string_properties: HashMap<String, String>,
        numeric_properties: HashMap<String, f64>,
        count_multiple: Option<i32>,
    ) -> impl Future<Output = Result<realtime::PartyMatchmakerTicket, Error>> + Send + use<> {
        let reply = self.request(Message::PartyMatchmakerAdd(realtime::PartyMatchmakerAdd {
            party_id: party_id.to_owned(),
            min_count,
            max_count,
            query: query.to_owned(),
            string_properties,
            numeric_properties,
            count_multiple: count_multiple.map(|value| pbjson_types::Int32Value { value }),
        }));
        async move {
            match reply.await?.message {
                Some(Message::PartyMatchmakerTicket(ticket)) => Ok(ticket),
                other => Err(unexpected("PartyMatchmakerTicket", other)),
            }
        }
    }

    /// Cancels the party matchmaking `ticket`. Only the leader may.
    ///
    /// A ticket the server already dropped, for example after a membership
    /// change, fails with `Error closing party: matchmaker ticket not found`;
    /// the server's text says "closing party" for this request. `party_id`
    /// is opaque. Failures arrive as [`Error::Realtime`] with `BadInput` and
    /// the server text, for example "party leader only".
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::removeMatchmakerParty`.
    pub fn remove_matchmaker_party(
        &self,
        party_id: &str,
        ticket: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::PartyMatchmakerRemove(
            realtime::PartyMatchmakerRemove {
                party_id: party_id.to_owned(),
                ticket: ticket.to_owned(),
            },
        ));
        async move { reply.await.map(drop) }
    }
}

#[cfg(test)]
#[path = "party_members_tests.rs"]
mod tests;
