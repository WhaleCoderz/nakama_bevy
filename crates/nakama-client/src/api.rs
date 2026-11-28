//! Nakama REST API messages (`nakama.api`), generated from `api.proto`.
//!
//! JSON (de)serialization uses proto field names, as the Nakama REST gateway does.
//!
//! An optional proto field (a `google.protobuf` wrapper or a proto3 `optional`)
//! is an `Option<T>`, and `None` means "not sent". `Some(0)`, `Some(false)` and
//! `Some("")` are sent.

#![allow(missing_docs, clippy::all)]

include!("generated/nakama.api.rs");
include!("generated/nakama.api.serde.rs");

pub use crate::client::{StoragePermissionRead, StoragePermissionWrite};

#[cfg(test)]
mod tests {
    use super::*;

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
