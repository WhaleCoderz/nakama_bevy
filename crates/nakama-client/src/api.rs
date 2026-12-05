//! Nakama REST API messages (`nakama.api`), generated from `api.proto`.
//!
//! JSON (de)serialization uses proto field names, as the Nakama REST gateway does.
//!
//! An optional proto field (a `google.protobuf` wrapper or a proto3 `optional`)
//! is an `Option<T>`, and `None` means "not sent". `Some(0)`, `Some(false)` and
//! `Some("")` are sent.
//!
//! The generated `group_user_list::group_user::State` and
//! `user_group_list::user_group::State` stay public here, but no method takes
//! them: use [`GroupMemberState`] for a group member's state, and
//! [`StoragePermissionRead`] and [`StoragePermissionWrite`] for storage
//! permissions.

#![allow(missing_docs, clippy::all)]

include!("generated/nakama.api.rs");
include!("generated/nakama.api.serde.rs");

pub use crate::client::{GroupMemberState, StoragePermissionRead, StoragePermissionWrite};

/// Hand-written `Debug` for the messages that carry a store purchase token,
/// a raw store reply or a cursor that embeds a transaction id. Codegen skips
/// their derived `Debug` (`xtask/src/codegen.rs`). The sensitive fields print
/// as `<redacted>`; every other field stays visible. `store` and
/// `environment` print as raw `i32` on purpose: `store()` would show
/// `AppleAppStore` for a runtime provider's code, 100.
mod redacted {
    #![warn(clippy::all)]

    use super::{SubscriptionList, ValidatedPurchase, ValidatedSubscription};
    use std::fmt;

    impl fmt::Debug for ValidatedPurchase {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let redacted = format_args!("<redacted>");
            f.debug_struct("ValidatedPurchase")
                .field("user_id", &self.user_id)
                .field("product_id", &self.product_id)
                .field("transaction_id", &redacted)
                .field("store", &self.store)
                .field("purchase_time", &self.purchase_time)
                .field("create_time", &self.create_time)
                .field("update_time", &self.update_time)
                .field("refund_time", &self.refund_time)
                .field("provider_response", &redacted)
                .field("environment", &self.environment)
                .field("seen_before", &self.seen_before)
                .field("provider", &self.provider)
                .finish()
        }
    }

    /// Prints a cursor as `""` when empty (no more pages) and `<redacted>`
    /// otherwise: the cursor embeds the original transaction id.
    fn cursor(cursor: &str) -> fmt::Arguments<'_> {
        if cursor.is_empty() {
            format_args!("\"\"")
        } else {
            format_args!("<redacted>")
        }
    }

    impl fmt::Debug for SubscriptionList {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.debug_struct("SubscriptionList")
                .field("validated_subscriptions", &self.validated_subscriptions)
                .field("cursor", &cursor(&self.cursor))
                .field("prev_cursor", &cursor(&self.prev_cursor))
                .finish()
        }
    }

    impl fmt::Debug for ValidatedSubscription {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let redacted = format_args!("<redacted>");
            f.debug_struct("ValidatedSubscription")
                .field("user_id", &self.user_id)
                .field("product_id", &self.product_id)
                .field("original_transaction_id", &redacted)
                .field("store", &self.store)
                .field("purchase_time", &self.purchase_time)
                .field("create_time", &self.create_time)
                .field("update_time", &self.update_time)
                .field("environment", &self.environment)
                .field("expiry_time", &self.expiry_time)
                .field("refund_time", &self.refund_time)
                .field("provider_response", &redacted)
                .field("provider_notification", &redacted)
                .field("active", &self.active)
                .field("provider", &self.provider)
                .finish()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validated_purchase_debug_redacts_tokens() {
        let purchase = ValidatedPurchase {
            user_id: "user-1".to_owned(),
            product_id: "gems".to_owned(),
            transaction_id: "SECRET-TOKEN".to_owned(),
            provider_response: "SECRET-REPLY".to_owned(),
            provider: "fakestore".to_owned(),
            ..ValidatedPurchase::default()
        };

        let text = format!("{purchase:?}");

        assert!(!text.contains("SECRET"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
        assert!(
            text.contains("gems") && text.contains("fakestore"),
            "{text}"
        );
    }

    #[test]
    fn validated_subscription_debug_redacts_tokens() {
        let subscription = ValidatedSubscription {
            product_id: "pro".to_owned(),
            original_transaction_id: "SECRET-ORIGINAL".to_owned(),
            provider_response: "SECRET-REPLY".to_owned(),
            provider_notification: "SECRET-NOTE".to_owned(),
            active: true,
            ..ValidatedSubscription::default()
        };

        let text = format!("{subscription:?}");

        assert!(!text.contains("SECRET"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
        assert!(text.contains("pro") && text.contains("true"), "{text}");
    }

    #[test]
    fn subscription_list_debug_redacts_cursors() {
        let list = SubscriptionList {
            validated_subscriptions: vec![ValidatedSubscription {
                original_transaction_id: "SECRET-ORIGINAL".to_owned(),
                ..ValidatedSubscription::default()
            }],
            cursor: "SECRET-CURSOR".to_owned(),
            prev_cursor: "SECRET-PREV".to_owned(),
        };
        let last_page = SubscriptionList {
            cursor: String::new(),
            ..list.clone()
        };

        let text = format!("{list:?}");
        let last = format!("{last_page:?}");

        assert!(!text.contains("SECRET"), "{text}");
        assert!(text.contains("<redacted>"), "{text}");
        assert!(last.contains(r#"cursor: """#), "{last}");
        assert!(!last.contains("SECRET-CURSOR"), "{last}");
    }

    #[test]
    fn validated_purchase_store_decodes_numbers() {
        let decode = |store: u32| -> ValidatedPurchase {
            serde_json::from_str(&format!(r#"{{"store":{store}}}"#)).unwrap()
        };

        assert_eq!(decode(1).store(), StoreProvider::GooglePlayStore);
        // Nakama sends a runtime provider's code, 100 for `fakestore`; an
        // unknown value decodes to variant 0.
        assert_eq!(decode(100).store, 0);
    }

    #[test]
    fn session_json_uses_proto_field_names() {
        let s: Session =
            serde_json::from_str(r#"{"created":true,"token":"t","refresh_token":"r"}"#).unwrap();
        assert_eq!(
            (s.created, s.token.as_str(), s.refresh_token.as_str()),
            (true, "t", "r")
        );
    }

    #[test]
    fn int64_accepts_string_and_enum_accepts_number() {
        let g: AccountGameCenter = serde_json::from_str(r#"{"timestamp_seconds":"5"}"#).unwrap();
        assert_eq!(g.timestamp_seconds, 5);
        let p: ValidatedPurchase = serde_json::from_str(r#"{"store":1}"#).unwrap();
        assert_eq!(p.store, StoreProvider::GooglePlayStore as i32);
    }

    /// A later server may add fields; installed clients must still decode.
    #[test]
    fn unknown_fields_are_ignored() {
        let json = r#"{
            "user": {"id": "u1", "field_added_later": {"nested": [1, 2]}},
            "field_added_in_a_later_server": 1
        }"#;
        let account: Account = serde_json::from_str(json).unwrap();
        assert_eq!(account.user.unwrap().id, "u1");
    }

    /// A later server may add enum values; they decode to the enum's default.
    #[test]
    fn unknown_enum_values_decode_to_default() {
        let by_number: ValidatedPurchase = serde_json::from_str(r#"{"store":99}"#).unwrap();
        let by_name: ValidatedPurchase =
            serde_json::from_str(r#"{"store":"STORE_ADDED_LATER"}"#).unwrap();
        assert_eq!(by_number.store, StoreProvider::default() as i32);
        assert_eq!(by_name.store, StoreProvider::default() as i32);
    }

    #[test]
    fn default_fields_are_omitted() {
        let v = serde_json::to_value(AccountDevice {
            id: "d".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v, serde_json::json!({"id": "d"}));
    }

    #[test]
    fn wrappers_are_plain_options_and_keep_presence() {
        let request = UpdateGroupRequest {
            group_id: "g".into(),
            name: Some(String::new()),
            open: Some(false),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            serde_json::json!({"group_id": "g", "name": "", "open": false})
        );
        let zero_limit = ListNotificationsRequest {
            limit: Some(0),
            ..Default::default()
        };
        assert_eq!(
            serde_json::to_value(zero_limit).unwrap(),
            serde_json::json!({"limit": 0})
        );
        let no_limit = ListNotificationsRequest::default();
        assert_eq!(
            serde_json::to_value(no_limit).unwrap(),
            serde_json::json!({})
        );
        let open: Group = serde_json::from_str(r#"{"id":"g","open":false}"#).unwrap();
        assert_eq!(open.open, Some(false));
        let absent: Group = serde_json::from_str(r#"{"id":"g"}"#).unwrap();
        assert_eq!(absent.open, None);
        let zero: Friend = serde_json::from_str(r#"{"state":0}"#).unwrap();
        assert_eq!(zero.state, Some(0));
        let none: Friend = serde_json::from_str("{}").unwrap();
        assert_eq!(none.state, None);
    }
}
