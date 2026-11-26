//! Error types shared by the whole client.

/// Errors returned by every fallible operation of this crate.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The server replied with a non-2xx status.
    #[error("server error {status} ({code:?}): {message}")]
    Api {
        /// HTTP status code.
        status: u16,
        /// gRPC status code reported by the server.
        code: GrpcCode,
        /// Human-readable message reported by the server.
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
    /// Unexpected internal failure, for example a task join error.
    #[error("internal error: {0}")]
    Internal(String),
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
}
