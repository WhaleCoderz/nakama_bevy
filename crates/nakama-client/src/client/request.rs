//! Request pipeline: URL and query, auth header, send, decode and error mapping.

use super::Inner;
use crate::routes::{Route, RouteAuth};
use crate::transport::{HttpRequest, HttpResponse};
use crate::{ClientConfig, Error, GrpcCode};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use url::Url;

/// The `body` argument of a request without a body.
pub(crate) const NO_BODY: Option<&()> = None;

/// Sends a request to `route` and decodes a 2xx JSON body as `T`.
///
/// `bearer` is the session token, required by [`RouteAuth::Bearer`] routes, or
/// the HTTP key for [`RouteAuth::HttpKey`] routes.
pub(crate) async fn call<B: Serialize, T: DeserializeOwned>(
    inner: &Inner,
    route: &Route,
    query: &[(&str, String)],
    body: Option<&B>,
    bearer: Option<&str>,
) -> Result<T, Error> {
    call_at(inner, route, route.path, query, body, bearer).await
}

/// Like [`call`], with `path` (from [`expand_path`]) in place of the route's.
pub(crate) async fn call_at<B: Serialize, T: DeserializeOwned>(
    inner: &Inner,
    route: &Route,
    path: &str,
    query: &[(&str, String)],
    body: Option<&B>,
    bearer: Option<&str>,
) -> Result<T, Error> {
    let body = execute(inner, route, path, query, body, bearer).await?;
    serde_json::from_slice(&body).map_err(|e| Error::Decode(e.to_string()))
}

/// Like [`call`], for endpoints whose response body carries nothing.
pub(crate) async fn call_unit<B: Serialize>(
    inner: &Inner,
    route: &Route,
    query: &[(&str, String)],
    body: Option<&B>,
    bearer: Option<&str>,
) -> Result<(), Error> {
    call_unit_at(inner, route, route.path, query, body, bearer).await
}

/// Like [`call_unit`], with `path` (from [`expand_path`]) in place of the
/// route's.
pub(crate) async fn call_unit_at<B: Serialize>(
    inner: &Inner,
    route: &Route,
    path: &str,
    query: &[(&str, String)],
    body: Option<&B>,
    bearer: Option<&str>,
) -> Result<(), Error> {
    execute(inner, route, path, query, body, bearer)
        .await
        .map(drop)
}

/// Every byte outside RFC 3986 unreserved (`A-Z a-z 0-9 - . _ ~`).
const PATH_VALUE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// Checks that `value` can be a single path segment: it must not contain `/`.
///
/// Nakama 3.42 decodes `%2F` before it routes a request, so an id with a `/`
/// would reach a different route than the one the method targets. A value that
/// is exactly `.` or `..` is rejected too: the URL parser removes such a
/// segment, so the request would go to the parent path. Ids that only contain
/// dots (`lb.v2`, `...`) pass. Returns `value` unchanged, or
/// [`Error::InvalidArgument`] naming `name`.
pub(crate) fn path_segment<'a>(name: &str, value: &'a str) -> Result<&'a str, Error> {
    if value == "." || value == ".." {
        return Err(Error::InvalidArgument(format!(
            "{name} must not be '.' or '..': the URL parser removes the segment"
        )));
    }
    if value.contains('/') {
        return Err(Error::InvalidArgument(format!(
            "{name} must not contain '/': the server decodes %2F before routing"
        )));
    }
    Ok(value)
}

/// Checks a value that may span several path segments, like the RPC id:
/// `/` is allowed, but the value must not be empty and no segment between
/// slashes may be empty, `.` or `..`. Returns `value` unchanged, or
/// [`Error::InvalidArgument`] naming `name`.
pub(crate) fn path_segments<'a>(name: &str, value: &'a str) -> Result<&'a str, Error> {
    if value
        .split('/')
        .any(|segment| matches!(segment, "" | "." | ".."))
    {
        return Err(Error::InvalidArgument(format!(
            "{name} must not be empty or have an empty, '.' or '..' segment"
        )));
    }
    Ok(value)
}

/// Replaces each `{name}` in a route's path template with its percent-encoded
/// value from `params`. A placeholder without a value, or a value without a
/// placeholder, is [`Error::Internal`]: it is a bug in the caller.
pub(crate) fn expand_path(template: &str, params: &[(&str, &str)]) -> Result<String, Error> {
    let mut path = String::with_capacity(template.len());
    let mut used = vec![false; params.len()];
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let (before, tail) = rest.split_at(start);
        let end = tail
            .find('}')
            .ok_or_else(|| Error::Internal(format!("unclosed placeholder in {template}")))?;
        let name = &tail[1..end];
        let index = params
            .iter()
            .position(|(key, _)| *key == name)
            .ok_or_else(|| Error::Internal(format!("no value for {{{name}}} in {template}")))?;
        used[index] = true;
        path.push_str(before);
        path.extend(utf8_percent_encode(params[index].1, PATH_VALUE));
        rest = &tail[end + 1..];
    }
    path.push_str(rest);
    match used.iter().position(|used| !used) {
        Some(index) => Err(Error::Internal(format!(
            "{} is not a placeholder of {template}",
            params[index].0
        ))),
        None => Ok(path),
    }
}

/// Builds and sends the request; returns the body of a 2xx response.
async fn execute<B: Serialize>(
    inner: &Inner,
    route: &Route,
    path: &str,
    query: &[(&str, String)],
    body: Option<&B>,
    bearer: Option<&str>,
) -> Result<Vec<u8>, Error> {
    let config = &inner.config;
    let mut headers = Vec::new();
    if let Some(value) = auth_header(config, route, bearer)? {
        headers.push(("Authorization".to_owned(), value));
    }
    let body = body
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|e| Error::Internal(format!("failed to encode request body: {e}")))?;
    if body.is_some() {
        headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
    }
    let request = HttpRequest {
        method: route.method,
        url: build_url(config, path, query)?,
        headers,
        body,
        timeout: config.timeout,
    };
    let response = inner.transport.send(request).await?;
    tracing::debug!(
        route = route.name,
        status = response.status,
        "nakama response"
    );
    if (200..300).contains(&response.status) {
        Ok(response.body)
    } else {
        Err(api_error(response))
    }
}

/// `{http|https}://{host}:{port}{path}` plus the percent-encoded `query`.
/// Repeated keys are kept, as array parameters need them.
fn build_url(config: &ClientConfig, path: &str, query: &[(&str, String)]) -> Result<String, Error> {
    let scheme = if config.use_ssl { "https" } else { "http" };
    let base = format!("{scheme}://{}:{}{path}", config.host, config.port);
    let mut url =
        Url::parse(&base).map_err(|e| Error::Transport(format!("invalid server URL: {e}")))?;
    if !query.is_empty() {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in query {
            pairs.append_pair(key, value);
        }
    }
    Ok(url.into())
}

/// HTTP Basic credentials with `user` and an empty password.
fn basic(user: &str) -> String {
    format!("Basic {}", STANDARD.encode(format!("{user}:")))
}

/// The `Authorization` header value `route` needs, if any.
fn auth_header(
    config: &ClientConfig,
    route: &Route,
    bearer: Option<&str>,
) -> Result<Option<String>, Error> {
    match route.auth {
        RouteAuth::None => Ok(None),
        RouteAuth::Basic => Ok(Some(basic(&config.server_key))),
        RouteAuth::HttpKey => match bearer {
            Some(key) => Ok(Some(basic(key))),
            None => Err(Error::Internal(format!("{} needs an HTTP key", route.name))),
        },
        RouteAuth::Bearer => match bearer {
            Some(token) => Ok(Some(format!("Bearer {token}"))),
            None => Err(Error::Internal(format!(
                "{} needs a session token",
                route.name
            ))),
        },
    }
}

/// Error body of the Nakama REST gateway, e.g. `{"code":16,"message":"..."}`.
#[derive(serde::Deserialize)]
struct ApiErrorBody {
    code: i32,
    #[serde(default)]
    message: String,
}

/// The message of the [`Error::Api`] a 3xx reply becomes.
const REDIRECT_NOT_FOLLOWED: &str = "the server answered with a redirect, which the client does not follow; check host, port and use_ssl";

/// Maps a non-2xx response to [`Error::Api`]. A body that is not a gateway
/// error becomes `GrpcCode::Unknown` with the raw body as the message.
fn api_error(response: HttpResponse) -> Error {
    let status = response.status;
    if (300..400).contains(&status) {
        return Error::Api {
            status,
            code: GrpcCode::Unknown,
            message: REDIRECT_NOT_FOLLOWED.to_owned(),
        };
    }
    match serde_json::from_slice::<ApiErrorBody>(&response.body) {
        Ok(body) => Error::Api {
            status,
            code: GrpcCode::from_i32(body.code),
            message: body.message,
        },
        Err(_) => Error::Api {
            status,
            code: GrpcCode::Unknown,
            message: String::from_utf8_lossy(&response.body).into_owned(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::fixtures::client;
    use crate::testing::{FakeHttpTransport, json_response};
    use crate::{api, routes};

    fn raw_response(status: u16, body: &'static [u8]) -> HttpResponse {
        HttpResponse {
            status,
            body: body.to_vec(),
        }
    }

    #[tokio::test]
    async fn redirect_is_an_api_error() {
        let fake = FakeHttpTransport::new(|_| raw_response(301, b""));
        let client = client(&fake);

        let result = call_unit(&client.inner, &routes::GET_ACCOUNT, &[], NO_BODY, Some("t")).await;

        assert_eq!(
            result,
            Err(Error::Api {
                status: 301,
                code: GrpcCode::Unknown,
                message: REDIRECT_NOT_FOLLOWED.to_owned(),
            })
        );
        assert_eq!(fake.requests().len(), 1);
    }

    #[tokio::test]
    async fn api_error_is_typed() {
        let body = serde_json::json!({"code": 16, "message": "Auth token invalid"});
        let fake = FakeHttpTransport::new(move |_| json_response(401, body.clone()));
        let err = client(&fake).healthcheck().await.unwrap_err();
        assert_eq!(
            err,
            Error::Api {
                status: 401,
                code: GrpcCode::Unauthenticated,
                message: "Auth token invalid".into(),
            }
        );
    }

    #[tokio::test]
    async fn unparseable_error_body() {
        let fake = FakeHttpTransport::new(|_| raw_response(500, b"oops"));
        let err = client(&fake).healthcheck().await.unwrap_err();
        assert_eq!(
            err,
            Error::Api {
                status: 500,
                code: GrpcCode::Unknown,
                message: "oops".into(),
            }
        );
    }

    #[tokio::test]
    async fn malformed_success_body_is_decode_error() {
        let fake = FakeHttpTransport::new(|_| raw_response(200, b"not json"));
        let client = client(&fake);
        let result: Result<api::Account, Error> =
            call(&client.inner, &routes::GET_ACCOUNT, &[], NO_BODY, Some("t")).await;
        assert!(matches!(result, Err(Error::Decode(_))), "got {result:?}");
    }

    #[tokio::test]
    async fn http_key_route_without_key_is_internal_error() {
        let fake = FakeHttpTransport::new(|_| json_response(200, serde_json::json!({})));
        let client = client(&fake);
        let route = Route {
            auth: RouteAuth::HttpKey,
            ..routes::GET_ACCOUNT
        };
        let result = call_unit(&client.inner, &route, &[], NO_BODY, None).await;
        assert!(matches!(result, Err(Error::Internal(_))), "got {result:?}");
        assert!(fake.requests().is_empty());
    }

    #[tokio::test]
    async fn bearer_route_without_token_is_internal_error() {
        let fake = FakeHttpTransport::new(|_| json_response(200, serde_json::json!({})));
        let client = client(&fake);
        let result = call_unit(&client.inner, &routes::GET_ACCOUNT, &[], NO_BODY, None).await;
        assert!(matches!(result, Err(Error::Internal(_))), "got {result:?}");
        assert!(fake.requests().is_empty());
    }

    #[test]
    fn url_uses_scheme_host_and_port() {
        let config = ClientConfig {
            use_ssl: true,
            host: "example.com".into(),
            ..ClientConfig::default()
        };
        let url = build_url(&config, "/healthcheck", &[]).unwrap();
        assert_eq!(url, "https://example.com:7350/healthcheck");
    }

    #[test]
    fn invalid_host_is_transport_error() {
        let config = ClientConfig {
            host: "bad host".into(),
            ..ClientConfig::default()
        };
        let result = build_url(&config, "/healthcheck", &[]);
        assert!(matches!(result, Err(Error::Transport(_))), "got {result:?}");
    }

    #[test]
    fn expand_path_encodes_each_value() {
        let path = expand_path("/v2/channel/{channelId}", &[("channelId", "2...my room/é")]);
        assert_eq!(path, Ok("/v2/channel/2...my%20room%2F%C3%A9".to_owned()));
    }

    #[test]
    fn path_segment_rejects_a_slash_and_keeps_the_rest() {
        assert_eq!(path_segment("id", "my saves é"), Ok("my saves é"));
        let result = path_segment("collection", "a/b");
        let Err(Error::InvalidArgument(message)) = result else {
            panic!("got {result:?}");
        };
        assert!(
            message.starts_with("collection must not contain '/'"),
            "{message}"
        );
    }

    #[test]
    fn path_segment_rejects_dot_segments_but_not_dotted_ids() {
        for id in [".", ".."] {
            let result = path_segment("collection", id);
            let Err(Error::InvalidArgument(message)) = result else {
                panic!("{id}: got {result:?}");
            };
            assert!(message.starts_with("collection must not be"), "{message}");
        }
        for id in ["lb.v2", "...", ".a", "a.", "..a"] {
            assert_eq!(path_segment("id", id), Ok(id));
        }
    }

    #[test]
    fn expand_path_keeps_unreserved_bytes() {
        let path = expand_path("/v2/x/{a}/{b}", &[("a", "2...lobby"), ("b", "a-b_c~d")]);
        assert_eq!(path, Ok("/v2/x/2...lobby/a-b_c~d".to_owned()));
    }

    #[test]
    fn expand_path_rejects_a_missing_or_extra_param() {
        let missing = expand_path("/v2/rpc/{id}", &[]);
        assert!(
            matches!(missing, Err(Error::Internal(_))),
            "got {missing:?}"
        );
        let extra = expand_path("/v2/account", &[("id", "x")]);
        assert!(matches!(extra, Err(Error::Internal(_))), "got {extra:?}");
    }
}
