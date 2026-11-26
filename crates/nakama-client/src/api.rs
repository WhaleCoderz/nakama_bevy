//! Nakama REST API messages (`nakama.api`), generated from `api.proto`.
//!
//! JSON (de)serialization uses proto field names, as the Nakama REST gateway does.

#![allow(missing_docs, clippy::all)]

include!("generated/nakama.api.rs");
include!("generated/nakama.api.serde.rs");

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

    #[test]
    fn default_fields_are_omitted() {
        let v = serde_json::to_value(AccountDevice {
            id: "d".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(v, serde_json::json!({"id": "d"}));
    }
}
