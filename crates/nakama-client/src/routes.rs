//! REST route table generated from the Nakama swagger (`cargo xtask codegen`).

#![allow(dead_code)] // consumed by the client in later tasks

use crate::transport::HttpMethod;

/// Authentication scheme a route expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RouteAuth {
    /// No `Authorization` header.
    None,
    /// HTTP Basic with the server key.
    Basic,
    /// Bearer session token.
    Bearer,
    /// HTTP Basic with the server's HTTP key in place of the server key. The
    /// key travels where a bearer token would.
    HttpKey,
}

/// One REST operation.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Route {
    /// Operation name without the `Nakama_` prefix.
    pub name: &'static str,
    /// HTTP method.
    pub method: HttpMethod,
    /// Path template, e.g. `/v2/rpc/{id}`.
    pub path: &'static str,
    /// Auth scheme.
    pub auth: RouteAuth,
}

mod table {
    use super::*;
    include!("generated/routes.rs");
}
#[allow(unused_imports)]
pub(crate) use table::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_table_has_every_operation() {
        assert_eq!(ALL.len(), 93);
    }

    #[test]
    fn authenticate_device_route() {
        assert_eq!(AUTHENTICATE_DEVICE.path, "/v2/account/authenticate/device");
        assert_eq!(AUTHENTICATE_DEVICE.method, HttpMethod::Post);
        assert_eq!(AUTHENTICATE_DEVICE.auth, RouteAuth::Basic);
    }

    #[test]
    fn healthcheck_needs_no_auth() {
        assert_eq!(HEALTHCHECK.auth, RouteAuth::None);
    }

    #[test]
    fn get_account_uses_bearer() {
        assert_eq!(GET_ACCOUNT.auth, RouteAuth::Bearer);
    }
}
