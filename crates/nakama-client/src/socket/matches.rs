//! Realtime match and matchmaker requests.
//!
//! Each method is a thin wrapper that builds the proto message with every
//! field, sends it through [`Socket::request`] (or `send_unacked` for match
//! data) and unwraps the typed reply.

use super::Socket;
use crate::Error;
use crate::realtime::{self, Envelope, envelope::Message, match_join};
use std::collections::HashMap;
use std::future::Future;

impl Socket {
    /// Creates a realtime match, named when `name` is not empty.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::createMatch`.
    pub fn create_match(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<realtime::Match, Error>> + Send + use<> {
        let reply = self.request(Message::MatchCreate(realtime::MatchCreate {
            name: name.to_owned(),
        }));
        async move { into_match(reply.await?) }
    }

    /// Joins the match `match_id`, passing `metadata` to the match handler.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::joinMatch`.
    pub fn join_match(
        &self,
        match_id: &str,
        metadata: HashMap<String, String>,
    ) -> impl Future<Output = Result<realtime::Match, Error>> + Send + use<> {
        self.join(match_join::Id::MatchId(match_id.to_owned()), metadata)
    }

    /// Joins the match a matchmaker result `token` points to, passing
    /// `metadata` to the match handler.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::joinMatchByToken`.
    pub fn join_match_by_token(
        &self,
        token: &str,
        metadata: HashMap<String, String>,
    ) -> impl Future<Output = Result<realtime::Match, Error>> + Send + use<> {
        self.join(match_join::Id::Token(token.to_owned()), metadata)
    }

    /// Leaves the match `match_id`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::leaveMatch`.
    pub fn leave_match(
        &self,
        match_id: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::MatchLeave(realtime::MatchLeave {
            match_id: match_id.to_owned(),
        }));
        async move { reply.await.map(drop) }
    }

    /// Sends `data` with `op_code` to the match `match_id`.
    ///
    /// An empty `presences` delivers to everyone in the match. The server
    /// does not answer match data, so the future resolves once the frame is
    /// written.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::sendMatchData`.
    pub fn send_match_data(
        &self,
        match_id: &str,
        op_code: i64,
        data: &[u8],
        presences: &[realtime::UserPresence],
        reliable: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        self.send_unacked(Message::MatchDataSend(realtime::MatchDataSend {
            match_id: match_id.to_owned(),
            op_code,
            data: data.to_vec(),
            presences: presences.to_vec(),
            reliable,
        }))
    }

    /// Starts matchmaking and returns the ticket that can cancel it.
    ///
    /// `count_multiple` asks for a player count that is a multiple of it.
    /// The matched users arrive as [`RealtimeEvent::MatchmakerMatched`].
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::addMatchmaker`.
    ///
    /// [`RealtimeEvent::MatchmakerMatched`]: super::RealtimeEvent::MatchmakerMatched
    pub fn add_matchmaker(
        &self,
        min_count: i32,
        max_count: i32,
        query: &str,
        string_properties: HashMap<String, String>,
        numeric_properties: HashMap<String, f64>,
        count_multiple: Option<i32>,
    ) -> impl Future<Output = Result<realtime::MatchmakerTicket, Error>> + Send + use<> {
        let reply = self.request(Message::MatchmakerAdd(realtime::MatchmakerAdd {
            min_count,
            max_count,
            query: query.to_owned(),
            string_properties,
            numeric_properties,
            count_multiple: count_multiple.map(|value| pbjson_types::Int32Value { value }),
        }));
        async move {
            match reply.await?.message {
                Some(Message::MatchmakerTicket(ticket)) => Ok(ticket),
                other => Err(unexpected("MatchmakerTicket", other)),
            }
        }
    }

    /// Cancels the matchmaking `ticket`.
    ///
    /// Counterpart of nakama-cpp `NRtClientInterface::removeMatchmaker`.
    pub fn remove_matchmaker(
        &self,
        ticket: &str,
    ) -> impl Future<Output = Result<(), Error>> + Send + use<> {
        let reply = self.request(Message::MatchmakerRemove(realtime::MatchmakerRemove {
            ticket: ticket.to_owned(),
        }));
        async move { reply.await.map(drop) }
    }

    fn join(
        &self,
        id: match_join::Id,
        metadata: HashMap<String, String>,
    ) -> impl Future<Output = Result<realtime::Match, Error>> + Send + use<> {
        let reply = self.request(Message::MatchJoin(realtime::MatchJoin {
            id: Some(id),
            metadata,
        }));
        async move { into_match(reply.await?) }
    }
}

fn into_match(reply: Envelope) -> Result<realtime::Match, Error> {
    match reply.message {
        Some(Message::Match(found)) => Ok(found),
        other => Err(unexpected("Match", other)),
    }
}

pub(super) fn unexpected(wanted: &str, got: Option<Message>) -> Error {
    let got = got.map_or("an empty reply", |message| message_name(&message));
    Error::Decode(format!("expected a {wanted} reply, got {got}"))
}

/// The variant name only, so no payload ends up in an error.
fn message_name(message: &Message) -> &'static str {
    match message {
        Message::Channel(_) => "Channel",
        Message::ChannelMessageAck(_) => "ChannelMessageAck",
        Message::Match(_) => "Match",
        Message::MatchmakerTicket(_) => "MatchmakerTicket",
        Message::Error(_) => "Error",
        Message::Party(_) => "Party",
        Message::PartyJoinRequest(_) => "PartyJoinRequest",
        Message::PartyMatchmakerTicket(_) => "PartyMatchmakerTicket",
        Message::Rpc(_) => "Rpc",
        Message::Status(_) => "Status",
        _ => "another message",
    }
}

#[cfg(test)]
#[path = "matches_tests.rs"]
mod tests;
