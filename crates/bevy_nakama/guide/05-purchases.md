Purchases and subscriptions: forward a store receipt to Nakama for validation, and tell `store`
from `provider` in the answer.

About the server, this chapter only restates what the methods' own documentation says. Each
method's rustdoc also lists the answers pinned against Nakama 3.42, for example on a server with no
store credentials.

# Forward a store receipt

This crate has no store SDK. The game buys through the store's own SDK, then forwards what the
store returned to Nakama with one of these methods:

| Store | Purchase | Subscription | What to forward |
|---|---|---|---|
| Apple App Store | [`validate_purchase_apple`] | [`validate_subscription_apple`] | `receipt`: the base64 receipt data or a StoreKit 2 JWS |
| Google Play | [`validate_purchase_google`] | [`validate_subscription_google`] | `purchase`: the JSON-encoded Google purchase payload; for a subscription, `receipt`: the JSON-encoded Google receipt |
| Huawei AppGallery | [`validate_purchase_huawei`] | | `purchase`: the JSON-encoded `InAppPurchaseData`, and its `signature` |
| Samsung Galaxy Store | [`validate_purchase_samsung`] | | `purchase_id`: the id from the Samsung IAP SDK `PurchaseVo` |
| Facebook Instant Games | [`validate_purchase_facebook_instant`] | | `signed_request`: the base64 `signedRequest` receipt payload |
| A provider registered on the server | [`validate_purchase`] | [`validate_subscription`] | the provider's name and a `payload` (see below) |

Every validation method takes `persist`. `None` sends no `persist` key, and the server's default
is to store the purchase or subscription. `Some(false)` validates without storing it.

The store-specific purchase methods answer with the validated purchases in
`validated_purchases`, and the store-specific subscription methods with the validated
subscription in `validated_subscription`.

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::nakama_client::api;
use bevy_nakama::prelude::*;

/// Forwards the receipt that StoreKit gave the game.
fn validate_apple(commands: &mut Commands, nakama: &Nakama, session: &Session, receipt: &str) {
    commands
        .spawn_nakama_task(nakama.validate_purchase_apple(session, receipt, None))
        .observe(|done: On<NakamaTaskDone<api::ValidatePurchaseResponse>>| {
            match &done.result {
                Ok(response) => {
                    for purchase in &response.validated_purchases {
                        info!("validated {}", purchase.product_id);
                    }
                }
                Err(e) => warn!("validation failed: {e}"),
            }
        });
}
```

# `store` against `provider`

Each validated purchase and subscription has a `store` and a `provider`. `provider` is empty for
the built-in stores, and then `store` identifies the store.

For a provider registered on the server, Nakama answers with `provider` set to the provider's
name. On the wire, `store` then carries the provider's code, which the client decodes to 0, and 0
reads as `AppleAppStore`. So read `provider`, not `store`, for a runtime provider: a non-empty
`provider` means `store` cannot be trusted. A page of [`list_subscriptions`] can mix both kinds of
row.

```rust
use bevy_nakama::nakama_client::api;

/// Who validated `purchase`: a provider's name, or a built-in store.
fn validated_by(purchase: &api::ValidatedPurchase) -> String {
    if !purchase.provider.is_empty() {
        return purchase.provider.clone();
    }
    api::StoreProvider::try_from(purchase.store)
        .map_or_else(|_| "unknown store".to_owned(), |store| store.as_str_name().to_owned())
}
```

# A provider registered on the server

[`validate_purchase`] and [`validate_subscription`] send a `payload` to the provider named by
`provider`, and answer with `purchase` and `subscription`:

- `payload` is a `google.protobuf.Struct`, so its numbers travel as doubles: send 64-bit ids as
  strings.
- `provider` must not contain `/` and must not be `.` or `..`. Otherwise the call fails with
  [`Error::InvalidArgument`] and sends no request.
- A `provider` named like a built-in store shares its URL with that store's own route, and the
  store's handler answers, not the generic one. Use the store methods above for the built-in
  stores.
- When the provider rejects the payload, the call fails with the provider's own error.
- A provider that answers with code 16 (`Unauthenticated`) becomes a 401, which the client
  returns as it is. Only Nakama's own `Auth token invalid` 401 refreshes the session and resends
  the payload once, so a provider's rejection is never validated twice.

```rust,no_run
use bevy::prelude::*;
use bevy_nakama::nakama_client::{api, pbjson_types};
use bevy_nakama::prelude::*;

/// Sends an order to the provider the server registered as `my_provider`.
/// The keys are whatever that provider reads.
fn validate_order(commands: &mut Commands, nakama: &Nakama, session: &Session, order_id: &str) {
    let payload: pbjson_types::Struct = [(
        "order_id".to_owned(),
        pbjson_types::Value::from(order_id.to_owned()),
    )]
    .into_iter()
    .collect();
    commands
        .spawn_nakama_task(nakama.validate_purchase(session, "my_provider", payload, None))
        .observe(|done: On<NakamaTaskDone<api::ValidateIapPurchaseResponse>>| {
            match &done.result {
                Ok(response) => info!("{} purchases validated", response.purchase.len()),
                Err(e) => warn!("validation failed: {e}"),
            }
        });
}
```

# Stored subscriptions

- [`get_subscription`] fetches one stored subscription of the session's user by `product_id`.
  When the user has no stored subscription for that product, it fails with 404 `NotFound`.
- [`list_subscriptions`] lists the user's stored subscriptions page by page. `limit` `None` gives a
  page of 100. `cursor` is `None` for the first page, or the `cursor` of the previous page for the
  next one. Expired subscriptions are listed too, with `active` false.

For a stored subscription, `provider_response` is a JSON string that holds the store's JSON,
encoded twice. With `persist` `Some(false)`, the validation's answer holds the store's JSON as is.

Next: [Errors and retries](crate::guide::errors).

[`validate_purchase_apple`]: nakama_client::Client::validate_purchase_apple
[`validate_purchase_google`]: nakama_client::Client::validate_purchase_google
[`validate_purchase_huawei`]: nakama_client::Client::validate_purchase_huawei
[`validate_purchase_samsung`]: nakama_client::Client::validate_purchase_samsung
[`validate_purchase_facebook_instant`]: nakama_client::Client::validate_purchase_facebook_instant
[`validate_purchase`]: nakama_client::Client::validate_purchase
[`validate_subscription_apple`]: nakama_client::Client::validate_subscription_apple
[`validate_subscription_google`]: nakama_client::Client::validate_subscription_google
[`validate_subscription`]: nakama_client::Client::validate_subscription
[`get_subscription`]: nakama_client::Client::get_subscription
[`list_subscriptions`]: nakama_client::Client::list_subscriptions
[`Error::InvalidArgument`]: nakama_client::Error::InvalidArgument
