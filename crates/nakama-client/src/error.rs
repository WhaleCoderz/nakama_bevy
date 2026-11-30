//! Error types shared by the whole client.

use crate::socket::DisconnectInfo;
use std::collections::HashMap;

/// Errors returned by every fallible operation of this crate.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The server replied with a non-2xx status. A 3xx is reported here too,
    /// since redirects are not followed.
    #[error("server error {status} ({code:?}): {message}")]
    Api {
        /// HTTP status code.
        status: u16,
        /// gRPC status code reported by the server.
        code: GrpcCode,
        /// Human-readable message reported by the server or, for a 3xx, the
        /// client's own note.
        message: String,
    },
    /// Connect, DNS, TLS or IO failure.
    #[error("transport error: {0}")]
    Transport(String),
    /// The request exceeded the configured timeout.
    #[error("request timed out")]
    Timeout,
    /// A JWT could not be parsed.
    #[error("invalid token: {0}")]
    InvalidToken(String),
    /// The refresh token expired; the game must authenticate again.
    #[error("session expired")]
    SessionExpired,
    /// The response body did not match the expected type.
    #[error("failed to decode response: {0}")]
    Decode(String),
    /// An argument failed a client-side check, before any request was sent.
    ///
    /// The message names the argument and the reason. It never holds a
    /// secret.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    /// Unexpected internal failure, for example a task join error.
    #[error("internal error: {0}")]
    Internal(String),
    /// The server answered a realtime request with an error.
    #[error("realtime error {code:?}: {message}")]
    Realtime {
        /// Error code reported by the server.
        code: RealtimeErrorCode,
        /// Human-readable message reported by the server.
        message: String,
        /// Extra details, which differ for each error.
        context: HashMap<String, String>,
    },
    /// The operation needs a connected socket.
    #[error("socket is not connected")]
    NotConnected,
    /// The socket is already connected.
    #[error("socket is already connected")]
    AlreadyConnected,
    /// The socket disconnected before the operation finished.
    #[error("socket disconnected (code {}): {}", .0.code, .0.reason)]
    Disconnected(DisconnectInfo),
}

/// Error codes of a realtime `Error` message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum RealtimeErrorCode {
    /// The server hit an unexpected runtime exception (0).
    RuntimeException,
    /// The server did not recognize the payload (1).
    UnrecognizedPayload,
    /// A required payload was missing (2).
    MissingPayload,
    /// The input was invalid (3).
    BadInput,
    /// The match was not found (4).
    MatchNotFound,
    /// The match rejected the join (5).
    MatchJoinRejected,
    /// The runtime function was not found (6).
    RuntimeFunctionNotFound,
    /// The runtime function raised an exception (7).
    RuntimeFunctionException,
    /// A code this client does not know.
    Unknown(i32),
}

impl RealtimeErrorCode {
    /// Maps a numeric code (0..=7) to its variant; anything else is `Unknown`.
    pub fn from_i32(code: i32) -> Self {
        match code {
            0 => Self::RuntimeException,
            1 => Self::UnrecognizedPayload,
            2 => Self::MissingPayload,
            3 => Self::BadInput,
            4 => Self::MatchNotFound,
            5 => Self::MatchJoinRejected,
            6 => Self::RuntimeFunctionNotFound,
            7 => Self::RuntimeFunctionException,
            other => Self::Unknown(other),
        }
    }
}

impl From<crate::realtime::Error> for Error {
    fn from(e: crate::realtime::Error) -> Self {
        Error::Realtime {
            code: RealtimeErrorCode::from_i32(e.code),
            message: e.message,
            context: e.context,
        }
    }
}

/// Standard gRPC status codes, as reported in Nakama error bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum GrpcCode {
    /// `OK` (0)
    Ok,
    /// `CANCELLED` (1)
    Cancelled,
    /// `UNKNOWN` (2)
    Unknown,
    /// `INVALID_ARGUMENT` (3)
    InvalidArgument,
    /// `DEADLINE_EXCEEDED` (4)
    DeadlineExceeded,
    /// `NOT_FOUND` (5)
    NotFound,
    /// `ALREADY_EXISTS` (6)
    AlreadyExists,
    /// `PERMISSION_DENIED` (7)
    PermissionDenied,
    /// `RESOURCE_EXHAUSTED` (8)
    ResourceExhausted,
    /// `FAILED_PRECONDITION` (9)
    FailedPrecondition,
    /// `ABORTED` (10)
    Aborted,
    /// `OUT_OF_RANGE` (11)
    OutOfRange,
    /// `UNIMPLEMENTED` (12)
    Unimplemented,
    /// `INTERNAL` (13)
    Internal,
    /// `UNAVAILABLE` (14)
    Unavailable,
    /// `DATA_LOSS` (15)
    DataLoss,
    /// `UNAUTHENTICATED` (16)
    Unauthenticated,
}

impl GrpcCode {
    /// Maps a numeric gRPC code (0..=16) to its variant; anything else is `Unknown`.
    pub fn from_i32(code: i32) -> GrpcCode {
        match code {
            0 => GrpcCode::Ok,
            1 => GrpcCode::Cancelled,
            3 => GrpcCode::InvalidArgument,
            4 => GrpcCode::DeadlineExceeded,
            5 => GrpcCode::NotFound,
            6 => GrpcCode::AlreadyExists,
            7 => GrpcCode::PermissionDenied,
            8 => GrpcCode::ResourceExhausted,
            9 => GrpcCode::FailedPrecondition,
            10 => GrpcCode::Aborted,
            11 => GrpcCode::OutOfRange,
            12 => GrpcCode::Unimplemented,
            13 => GrpcCode::Internal,
            14 => GrpcCode::Unavailable,
            15 => GrpcCode::DataLoss,
            16 => GrpcCode::Unauthenticated,
            _ => GrpcCode::Unknown,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grpc_code_from_i32() {
        assert_eq!(GrpcCode::from_i32(16), GrpcCode::Unauthenticated);
        assert_eq!(GrpcCode::from_i32(5), GrpcCode::NotFound);
        assert_eq!(GrpcCode::from_i32(99), GrpcCode::Unknown);
    }

    #[test]
    fn realtime_error_maps_code_message_and_context() {
        let e: Error = crate::realtime::Error {
            code: 4,
            message: "gone".into(),
            context: [("k".into(), "v".into())].into(),
        }
        .into();
        assert_eq!(
            e,
            Error::Realtime {
                code: RealtimeErrorCode::MatchNotFound,
                message: "gone".into(),
                context: [("k".into(), "v".into())].into(),
            }
        );
        assert_eq!(
            RealtimeErrorCode::from_i32(99),
            RealtimeErrorCode::Unknown(99)
        );
        assert_eq!(
            RealtimeErrorCode::from_i32(7),
            RealtimeErrorCode::RuntimeFunctionException
        );
    }

    #[test]
    fn socket_state_errors_display() {
        assert_eq!(Error::NotConnected.to_string(), "socket is not connected");
        let info = DisconnectInfo {
            code: 4000,
            reason: "ping".into(),
            remote: false,
        };
        assert_eq!(
            Error::Disconnected(info).to_string(),
            "socket disconnected (code 4000): ping"
        );
    }
}
