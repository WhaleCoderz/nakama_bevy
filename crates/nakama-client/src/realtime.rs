//! Nakama realtime messages (`nakama.realtime`), generated from `realtime.proto`.

#![allow(missing_docs, clippy::all)]

include!("generated/nakama.realtime.rs");
include!("generated/nakama.realtime.serde.rs");

/// Hand-written `Debug` for the messages that carry a match token. Codegen
/// skips their derived `Debug` (`xtask/src/codegen.rs`). A token prints as
/// `Token(<redacted>)`; every other field stays visible, as derived.
///
/// prost-build matches a skipped path against nested types too, so
/// `MatchmakerUser`, which holds no token, needs its own impl here.
mod redacted {
    #![warn(clippy::all)]

    use super::{MatchJoin, MatchmakerMatched, match_join, matchmaker_matched};
    use std::fmt;

    /// Prints `Token(<redacted>)`.
    fn redacted_token(f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Token")
            .field(&format_args!("<redacted>"))
            .finish()
    }

    impl fmt::Debug for MatchmakerMatched {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("MatchmakerMatched")
                .field("ticket", &self.ticket)
                .field("users", &self.users)
                .field("self_", &self.self_)
                .field("id", &self.id)
                .finish()
        }
    }

    impl fmt::Debug for matchmaker_matched::Id {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::MatchId(id) => f.debug_tuple("MatchId").field(id).finish(),
                Self::Token(_) => redacted_token(f),
            }
        }
    }

    impl fmt::Debug for matchmaker_matched::MatchmakerUser {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("MatchmakerUser")
                .field("presence", &self.presence)
                .field("party_id", &self.party_id)
                .field("string_properties", &self.string_properties)
                .field("numeric_properties", &self.numeric_properties)
                .finish()
        }
    }

    impl fmt::Debug for MatchJoin {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("MatchJoin")
                .field("metadata", &self.metadata)
                .field("id", &self.id)
                .finish()
        }
    }

    impl fmt::Debug for match_join::Id {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::MatchId(id) => f.debug_tuple("MatchId").field(id).finish(),
                Self::Token(_) => redacted_token(f),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::*;
        use crate::RealtimeEvent;

        const TOKEN: &str = "SECRET-TOKEN";

        fn matched() -> MatchmakerMatched {
            let user = matchmaker_matched::MatchmakerUser {
                party_id: "p1".into(),
                ..Default::default()
            };
            MatchmakerMatched {
                ticket: "t1".into(),
                users: vec![user.clone()],
                self_: Some(user),
                id: Some(matchmaker_matched::Id::Token(TOKEN.into())),
            }
        }

        #[test]
        fn matchmaker_matched_debug_redacts_only_the_token() {
            let debug = format!("{:?}", matched());
            assert!(!debug.contains(TOKEN), "{debug}");
            for shown in ["Token(<redacted>)", "\"t1\"", "\"p1\"", "self_"] {
                assert!(debug.contains(shown), "{shown} missing: {debug}");
            }
            let id = matchmaker_matched::Id::Token(TOKEN.into());
            assert_eq!(format!("{id:?}"), "Token(<redacted>)");
        }

        #[test]
        fn realtime_event_debug_redacts_the_token() {
            let event = RealtimeEvent::MatchmakerMatched(matched());
            let debug = format!("{event:?}");
            assert!(!debug.contains(TOKEN), "{debug}");
        }

        #[test]
        fn envelope_with_match_join_debug_redacts_the_token() {
            let join = MatchJoin {
                id: Some(match_join::Id::Token(TOKEN.into())),
                metadata: [("k".into(), "v".into())].into(),
            };
            let envelope = Envelope {
                cid: "1".into(),
                message: Some(envelope::Message::MatchJoin(join)),
            };
            let debug = format!("{envelope:?}");
            assert!(!debug.contains(TOKEN), "{debug}");
            assert!(debug.contains("Token(<redacted>)"), "{debug}");
            assert!(debug.contains("\"k\": \"v\""), "{debug}");
        }

        #[test]
        fn match_ids_stay_visible() {
            let matched = matchmaker_matched::Id::MatchId("m1".into());
            assert_eq!(format!("{matched:?}"), "MatchId(\"m1\")");
            let join = match_join::Id::MatchId("m1".into());
            assert_eq!(format!("{join:?}"), "MatchId(\"m1\")");
        }
    }
}
