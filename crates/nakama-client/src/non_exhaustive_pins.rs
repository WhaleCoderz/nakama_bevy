//! Pins that these public types stay `#[non_exhaustive]`, so a minor release can extend them.
//!
//! Each `compile_fail` doctest fails only because of the attribute. Its twin is the same code
//! with what the attribute requires added, so a typo cannot make the `compile_fail` pass.
//!
//! `Frame`, matched without a wildcard arm.
//!
//! ```compile_fail
//! use nakama_client::transport::Frame;
//! fn f(frame: &Frame) {
//!     match frame {
//!         Frame::Text(_) => {}
//!         Frame::Binary(_) => {}
//!         Frame::Close { .. } => {}
//!     }
//! }
//! ```
//!
//! ```
//! use nakama_client::transport::Frame;
//! fn f(frame: &Frame) {
//!     match frame {
//!         Frame::Text(_) => {}
//!         Frame::Binary(_) => {}
//!         Frame::Close { .. } => {}
//!         _ => {}
//!     }
//! }
//! ```
//!
//! `ConnectRequest`, built with a struct literal.
//!
//! ```compile_fail
//! use nakama_client::transport::ConnectRequest;
//! use std::time::Duration;
//! let _ = ConnectRequest { url: String::new(), tls: None, timeout: Duration::ZERO };
//! ```
//!
//! ```
//! use nakama_client::transport::ConnectRequest;
//! use std::time::Duration;
//! fn f(r: &ConnectRequest) {
//!     let _: (&String, &Option<_>, Duration) = (&r.url, &r.tls, r.timeout);
//! }
//! ```
//!
//! `ChannelType`, matched without a wildcard arm.
//!
//! ```compile_fail
//! use nakama_client::ChannelType;
//! fn f(kind: ChannelType) {
//!     match kind {
//!         ChannelType::Room => {}
//!         ChannelType::DirectMessage => {}
//!         ChannelType::Group => {}
//!     }
//! }
//! ```
//!
//! ```
//! use nakama_client::ChannelType;
//! fn f(kind: ChannelType) {
//!     match kind {
//!         ChannelType::Room => {}
//!         ChannelType::DirectMessage => {}
//!         ChannelType::Group => {}
//!         _ => {}
//!     }
//! }
//! ```
//!
//! `StoragePermissionRead`, matched without a wildcard arm.
//!
//! ```compile_fail
//! use nakama_client::api::StoragePermissionRead;
//! fn f(p: StoragePermissionRead) {
//!     match p {
//!         StoragePermissionRead::NoRead => {}
//!         StoragePermissionRead::OwnerRead => {}
//!         StoragePermissionRead::PublicRead => {}
//!     }
//! }
//! ```
//!
//! ```
//! use nakama_client::api::StoragePermissionRead;
//! fn f(p: StoragePermissionRead) {
//!     match p {
//!         StoragePermissionRead::NoRead => {}
//!         StoragePermissionRead::OwnerRead => {}
//!         StoragePermissionRead::PublicRead => {}
//!         _ => {}
//!     }
//! }
//! ```
//!
//! `StoragePermissionWrite`, matched without a wildcard arm.
//!
//! ```compile_fail
//! use nakama_client::api::StoragePermissionWrite;
//! fn f(p: StoragePermissionWrite) {
//!     match p {
//!         StoragePermissionWrite::NoWrite => {}
//!         StoragePermissionWrite::OwnerWrite => {}
//!     }
//! }
//! ```
//!
//! ```
//! use nakama_client::api::StoragePermissionWrite;
//! fn f(p: StoragePermissionWrite) {
//!     match p {
//!         StoragePermissionWrite::NoWrite => {}
//!         StoragePermissionWrite::OwnerWrite => {}
//!         _ => {}
//!     }
//! }
//! ```
//!
//! `GroupMemberState`, matched without a wildcard arm.
//!
//! ```compile_fail
//! use nakama_client::api::GroupMemberState;
//! fn f(s: GroupMemberState) {
//!     match s {
//!         GroupMemberState::Superadmin => {}
//!         GroupMemberState::Admin => {}
//!         GroupMemberState::Member => {}
//!         GroupMemberState::JoinRequest => {}
//!         GroupMemberState::Banned => {}
//!     }
//! }
//! ```
//!
//! ```
//! use nakama_client::api::GroupMemberState;
//! fn f(s: GroupMemberState) {
//!     match s {
//!         GroupMemberState::Superadmin => {}
//!         GroupMemberState::Admin => {}
//!         GroupMemberState::Member => {}
//!         GroupMemberState::JoinRequest => {}
//!         GroupMemberState::Banned => {}
//!         _ => {}
//!     }
//! }
//! ```
