//! WebSocket frame type shared by the socket and its transports.

/// One WebSocket frame, as seen by the realtime socket.
///
/// `Debug` is safe to log: a frame never holds the socket URL or token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    /// A text frame. Carries one JSON envelope.
    Text(String),
    /// A binary frame. Carries one protobuf envelope.
    Binary(Vec<u8>),
    /// A close frame with its status code and reason.
    Close {
        /// WebSocket close status code.
        code: u16,
        /// Close reason sent by the peer, possibly empty.
        reason: String,
    },
}
