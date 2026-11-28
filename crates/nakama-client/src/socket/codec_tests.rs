use super::{decode, encode};
use crate::Error;
use crate::api::{ChannelMessage as ApiChannelMessage, Notification, Rpc};
use crate::realtime::matchmaker_matched::{Id as MatchedId, MatchmakerUser};
use crate::realtime::{
    Channel, ChannelJoin, ChannelLeave, ChannelMessageAck, ChannelMessageRemove,
    ChannelMessageSend, ChannelMessageUpdate, ChannelPresenceEvent, Envelope, Match, MatchCreate,
    MatchData, MatchDataSend, MatchJoin, MatchLeave, MatchPresenceEvent, MatchmakerAdd,
    MatchmakerMatched, MatchmakerRemove, MatchmakerTicket, Notifications, Party, PartyAccept,
    PartyClose, PartyCreate, PartyData, PartyDataSend, PartyJoin, PartyJoinRequest,
    PartyJoinRequestList, PartyLeader, PartyLeave, PartyMatchmakerAdd, PartyMatchmakerRemove,
    PartyMatchmakerTicket, PartyPresenceEvent, PartyPromote, PartyRemove, PartyUpdate, Ping, Pong,
    Status, StatusFollow, StatusPresenceEvent, StatusUnfollow, StatusUpdate, Stream, StreamData,
    StreamPresenceEvent, UserPresence, envelope, match_join,
};
use crate::socket::Protocol;
use crate::transport::Frame;
use pbjson_types::Timestamp;

fn presence() -> UserPresence {
    UserPresence {
        user_id: "u".into(),
        session_id: "s".into(),
        username: "bob".into(),
        persistence: true,
        status: Some("hi".into()),
    }
}

fn stream() -> Stream {
    Stream {
        mode: 100,
        subject: "su".into(),
        subcontext: "sc".into(),
        label: "l".into(),
    }
}

fn wrap(message: envelope::Message) -> Envelope {
    Envelope {
        cid: "7".into(),
        message: Some(message),
    }
}

fn match_data_send() -> MatchDataSend {
    MatchDataSend {
        match_id: "m".into(),
        op_code: 1,
        data: vec![1, 2],
        presences: vec![],
        reliable: true,
    }
}

#[test]
fn json_uses_proto_field_names_and_text_frames() {
    let env = wrap(envelope::Message::MatchDataSend(match_data_send()));
    let Frame::Text(json) = encode(Protocol::Json, &env).unwrap() else {
        panic!("text frame expected")
    };
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["cid"], "7");
    assert_eq!(v["match_data_send"]["match_id"], "m");
    assert_eq!(v["match_data_send"]["data"], "AQI=");
}

#[test]
fn protobuf_uses_binary_frames_and_round_trips() {
    let env = wrap(envelope::Message::MatchDataSend(match_data_send()));
    let frame = encode(Protocol::Protobuf, &env).unwrap();
    assert!(matches!(frame, Frame::Binary(_)));
    assert_eq!(decode(Protocol::Protobuf, &frame).unwrap(), env);
}

#[test]
fn wrapper_presence_survives_both_protocols() {
    let join = ChannelJoin {
        target: "t".into(),
        r#type: 2,
        persistence: Some(false),
        hidden: None,
    };
    let env = wrap(envelope::Message::ChannelJoin(join));
    let Frame::Text(json) = encode(Protocol::Json, &env).unwrap() else {
        panic!("text frame expected")
    };
    assert!(json.contains(r#""persistence":false"#), "got {json}");
    assert!(!json.contains("hidden"), "got {json}");
    for protocol in [Protocol::Json, Protocol::Protobuf] {
        let frame = encode(protocol, &env).unwrap();
        assert_eq!(decode(protocol, &frame).unwrap(), env);
    }
}

fn connection_messages() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::Ping(Ping {}),
        M::Pong(Pong {}),
        M::Error(crate::realtime::Error {
            code: 4,
            message: "gone".into(),
            context: [("k".into(), "v".into())].into(),
        }),
        M::Rpc(Rpc {
            id: "r".into(),
            payload: "{}".into(),
            http_key: "key".into(),
        }),
        M::Notifications(Notifications {
            notifications: vec![Notification {
                id: "n".into(),
                subject: "s".into(),
                content: "{}".into(),
                code: 2,
                sender_id: "u".into(),
                create_time: Some(pbjson_types::Timestamp {
                    seconds: 1,
                    nanos: 2,
                }),
                persistent: true,
            }],
        }),
    ]
}

fn status_messages() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::Status(Status {
            presences: vec![presence()],
        }),
        M::StatusFollow(StatusFollow {
            user_ids: vec!["u".into()],
            usernames: vec!["b".into()],
        }),
        M::StatusUnfollow(StatusUnfollow {
            user_ids: vec!["u".into()],
        }),
        M::StatusUpdate(StatusUpdate {
            status: Some("on".into()),
        }),
        M::StatusPresenceEvent(StatusPresenceEvent {
            joins: vec![presence()],
            leaves: vec![presence()],
        }),
    ]
}

fn match_messages() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::Match(Match {
            match_id: "m".into(),
            authoritative: true,
            label: Some("l".into()),
            size: 2,
            presences: vec![presence()],
            self_: Some(presence()),
        }),
        M::MatchCreate(MatchCreate { name: "n".into() }),
        M::MatchJoin(MatchJoin {
            metadata: [("k".into(), "v".into())].into(),
            id: Some(match_join::Id::MatchId("m".into())),
        }),
        M::MatchJoin(MatchJoin {
            metadata: Default::default(),
            id: Some(match_join::Id::Token("t".into())),
        }),
        M::MatchLeave(MatchLeave {
            match_id: "m".into(),
        }),
        M::MatchData(MatchData {
            match_id: "m".into(),
            presence: Some(presence()),
            op_code: 9,
            data: vec![0, 255],
            reliable: true,
        }),
        M::MatchDataSend(MatchDataSend {
            presences: vec![presence()],
            ..match_data_send()
        }),
        M::MatchPresenceEvent(MatchPresenceEvent {
            match_id: "m".into(),
            joins: vec![presence()],
            leaves: vec![presence()],
        }),
    ]
}

fn matchmaker_messages() -> Vec<envelope::Message> {
    use envelope::Message as M;
    let matched = |id| MatchmakerMatched {
        ticket: "t".into(),
        users: vec![MatchmakerUser {
            presence: Some(presence()),
            party_id: "p".into(),
            string_properties: [("k".into(), "v".into())].into(),
            numeric_properties: [("n".into(), 1.5)].into(),
        }],
        self_: Some(MatchmakerUser::default()),
        id: Some(id),
    };
    vec![
        M::MatchmakerAdd(MatchmakerAdd {
            min_count: 2,
            max_count: 4,
            query: "*".into(),
            string_properties: [("k".into(), "v".into())].into(),
            numeric_properties: [("n".into(), 2.5)].into(),
            count_multiple: Some(2),
        }),
        M::MatchmakerTicket(MatchmakerTicket { ticket: "t".into() }),
        M::MatchmakerRemove(MatchmakerRemove { ticket: "t".into() }),
        M::MatchmakerMatched(matched(MatchedId::MatchId("m".into()))),
        M::MatchmakerMatched(matched(MatchedId::Token("tok".into()))),
    ]
}

fn chat_messages() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::Channel(Channel {
            id: "c".into(),
            presences: vec![presence()],
            self_: Some(presence()),
            room_name: "r".into(),
            group_id: "g".into(),
            user_id_one: "u1".into(),
            user_id_two: "u2".into(),
        }),
        M::ChannelMessageAck(ChannelMessageAck {
            channel_id: "c".into(),
            message_id: "m".into(),
            code: Some(2),
            username: "bob".into(),
            create_time: Some(Timestamp {
                seconds: 1,
                nanos: 2,
            }),
            update_time: Some(Timestamp {
                seconds: 3,
                nanos: 4,
            }),
            persistent: Some(true),
            room_name: "r".into(),
            group_id: "g".into(),
            user_id_one: "u1".into(),
            user_id_two: "u2".into(),
        }),
    ]
}

fn channel_events() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::ChannelMessage(ApiChannelMessage {
            channel_id: "c".into(),
            message_id: "m".into(),
            code: Some(1),
            sender_id: "u".into(),
            username: "bob".into(),
            content: "{}".into(),
            create_time: Some(Timestamp {
                seconds: 1,
                nanos: 2,
            }),
            update_time: Some(Timestamp {
                seconds: 3,
                nanos: 4,
            }),
            persistent: Some(true),
            room_name: "r".into(),
            group_id: "g".into(),
            user_id_one: "u1".into(),
            user_id_two: "u2".into(),
        }),
        M::ChannelPresenceEvent(ChannelPresenceEvent {
            channel_id: "c".into(),
            joins: vec![presence()],
            leaves: vec![presence()],
            room_name: "r".into(),
            group_id: "g".into(),
            user_id_one: "u1".into(),
            user_id_two: "u2".into(),
        }),
    ]
}

fn chat_requests() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::ChannelJoin(ChannelJoin {
            target: "t".into(),
            r#type: 2,
            persistence: Some(true),
            hidden: Some(false),
        }),
        M::ChannelLeave(ChannelLeave {
            channel_id: "c".into(),
        }),
        M::ChannelMessageSend(ChannelMessageSend {
            channel_id: "c".into(),
            content: "{}".into(),
        }),
        M::ChannelMessageUpdate(ChannelMessageUpdate {
            channel_id: "c".into(),
            message_id: "m".into(),
            content: "{}".into(),
        }),
        M::ChannelMessageRemove(ChannelMessageRemove {
            channel_id: "c".into(),
            message_id: "m".into(),
        }),
    ]
}

fn stream_messages() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::StreamData(StreamData {
            stream: Some(stream()),
            sender: Some(presence()),
            data: "d".into(),
            reliable: true,
        }),
        M::StreamPresenceEvent(StreamPresenceEvent {
            stream: Some(stream()),
            joins: vec![presence()],
            leaves: vec![presence()],
        }),
    ]
}

fn party_requests() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::PartyCreate(PartyCreate {
            open: true,
            max_size: 4,
            label: "{}".into(),
            hidden: true,
        }),
        M::PartyJoin(PartyJoin {
            party_id: "p".into(),
        }),
        M::PartyLeave(PartyLeave {
            party_id: "p".into(),
        }),
        M::PartyClose(PartyClose {
            party_id: "p".into(),
        }),
        M::PartyUpdate(PartyUpdate {
            party_id: "p".into(),
            label: "{}".into(),
            open: true,
            hidden: true,
        }),
        M::PartyDataSend(PartyDataSend {
            party_id: "p".into(),
            op_code: 7,
            data: vec![0, 255],
        }),
        M::PartyJoinRequestList(PartyJoinRequestList {
            party_id: "p".into(),
        }),
    ]
}

fn party_member_requests() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::PartyPromote(PartyPromote {
            party_id: "p".into(),
            presence: Some(presence()),
        }),
        M::PartyAccept(PartyAccept {
            party_id: "p".into(),
            presence: Some(presence()),
        }),
        M::PartyRemove(PartyRemove {
            party_id: "p".into(),
            presence: Some(presence()),
        }),
        M::PartyMatchmakerAdd(PartyMatchmakerAdd {
            party_id: "p".into(),
            min_count: 2,
            max_count: 4,
            query: "*".into(),
            string_properties: [("k".to_string(), "v".to_string())].into(),
            numeric_properties: [("n".to_string(), 1.5)].into(),
            count_multiple: Some(2),
        }),
        M::PartyMatchmakerRemove(PartyMatchmakerRemove {
            party_id: "p".into(),
            ticket: "t".into(),
        }),
    ]
}

fn party_events() -> Vec<envelope::Message> {
    use envelope::Message as M;
    vec![
        M::Party(Party {
            party_id: "p".into(),
            open: true,
            hidden: true,
            max_size: 4,
            self_: Some(presence()),
            leader: Some(presence()),
            presences: vec![presence()],
            label: "{}".into(),
        }),
        M::PartyData(PartyData {
            party_id: "p".into(),
            presence: Some(presence()),
            op_code: 7,
            data: vec![0, 255],
        }),
        M::PartyPresenceEvent(PartyPresenceEvent {
            party_id: "p".into(),
            joins: vec![presence()],
            leaves: vec![presence()],
        }),
        M::PartyLeader(PartyLeader {
            party_id: "p".into(),
            presence: Some(presence()),
        }),
        M::PartyJoinRequest(PartyJoinRequest {
            party_id: "p".into(),
            presences: vec![presence()],
        }),
        M::PartyMatchmakerTicket(PartyMatchmakerTicket {
            party_id: "p".into(),
            ticket: "t".into(),
        }),
    ]
}

fn every_message() -> Vec<envelope::Message> {
    [
        connection_messages(),
        status_messages(),
        match_messages(),
        matchmaker_messages(),
        chat_messages(),
        channel_events(),
        chat_requests(),
        stream_messages(),
        party_requests(),
        party_member_requests(),
        party_events(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[test]
fn every_in_scope_message_round_trips_in_both_protocols() {
    for message in every_message() {
        let env = wrap(message);
        for protocol in [Protocol::Protobuf, Protocol::Json] {
            let frame = encode(protocol, &env).unwrap();
            assert_eq!(
                decode(protocol, &frame).unwrap(),
                env,
                "{protocol:?}: {env:?}"
            );
        }
    }
}

#[test]
fn decode_ignores_unknown_json_fields() {
    let frame = Frame::Text(r#"{"cid":"1","pong":{},"future_field":3}"#.into());
    let env = decode(Protocol::Json, &frame).unwrap();
    assert_eq!(
        env,
        Envelope {
            cid: "1".into(),
            message: Some(envelope::Message::Pong(Pong {}))
        }
    );
}

#[test]
fn decode_rejects_close_and_wrong_frame_kind() {
    let close = Frame::Close {
        code: 1000,
        reason: String::new(),
    };
    for protocol in [Protocol::Protobuf, Protocol::Json] {
        assert!(matches!(decode(protocol, &close), Err(Error::Decode(_))));
    }
    let text = Frame::Text("{}".into());
    assert!(matches!(
        decode(Protocol::Protobuf, &text),
        Err(Error::Decode(_))
    ));
    let binary = Frame::Binary(vec![]);
    assert!(matches!(
        decode(Protocol::Json, &binary),
        Err(Error::Decode(_))
    ));
}

#[test]
fn decode_rejects_malformed_payloads() {
    let bad_proto = Frame::Binary(vec![0xff, 0xff, 0xff]);
    assert!(matches!(
        decode(Protocol::Protobuf, &bad_proto),
        Err(Error::Decode(_))
    ));
    let bad_json = Frame::Text("not json".into());
    assert!(matches!(
        decode(Protocol::Json, &bad_json),
        Err(Error::Decode(_))
    ));
}
