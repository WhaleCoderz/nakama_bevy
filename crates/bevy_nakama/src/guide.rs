//! Guides to `bevy_nakama` and the client under it, one chapter per module.
//!
//! Read them in order the first time:
//!
//! 1. [`getting_started`]: the plugin, `ClientConfig` and a first login.
//! 2. [`sessions`]: authentication, automatic session refresh,
//!    `SessionRefreshed` and linking.
//! 3. [`realtime_socket`]: connecting, matches, chat, parties and disconnects.
//! 4. [`mobile`]: the example app, the app lifecycle and reconnecting, TLS,
//!    and plain HTTP for local servers only.
//! 5. [`purchases`]: forwarding a store receipt, and `store` against
//!    `provider`.
//! 6. [`errors`]: what each error means, what the client retries for you, and
//!    what to retry yourself.
//!
//! Every Rust snippet is compiled as a doctest. The ones that talk to a server
//! are compiled but not run.

#[doc = include_str!("../guide/01-getting-started.md")]
pub mod getting_started {}

#[doc = include_str!("../guide/02-sessions.md")]
pub mod sessions {}

#[doc = include_str!("../guide/03-realtime-socket.md")]
pub mod realtime_socket {}

#[doc = include_str!("../guide/04-mobile.md")]
pub mod mobile {}

#[doc = include_str!("../guide/05-purchases.md")]
pub mod purchases {}

#[doc = include_str!("../guide/06-errors.md")]
pub mod errors {}
