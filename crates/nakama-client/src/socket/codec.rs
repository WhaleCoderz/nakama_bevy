//! Encodes and decodes realtime envelopes for either wire format.

use crate::Error;
use crate::realtime::Envelope;
use crate::socket::Protocol;
use crate::transport::Frame;
use prost::Message;

/// Encodes `envelope`: protobuf becomes a binary frame, JSON a text frame.
// Used by the socket driver, which lands with the next task.
#[allow(dead_code)]
pub(crate) fn encode(protocol: Protocol, envelope: &Envelope) -> Result<Frame, Error> {
    match protocol {
        Protocol::Protobuf => Ok(Frame::Binary(envelope.encode_to_vec())),
        Protocol::Json => serde_json::to_string(envelope)
            .map(Frame::Text)
            .map_err(|e| Error::Decode(format!("failed to encode envelope: {e}"))),
    }
}

/// Decodes a frame of the kind `protocol` uses. Close frames and frames of the
/// other kind are `Error::Decode`.
// Used by the socket driver, which lands with the next task.
#[allow(dead_code)]
pub(crate) fn decode(protocol: Protocol, frame: &Frame) -> Result<Envelope, Error> {
    match (protocol, frame) {
        (Protocol::Protobuf, Frame::Binary(bytes)) => {
            Envelope::decode(bytes.as_slice()).map_err(|e| Error::Decode(e.to_string()))
        }
        (Protocol::Json, Frame::Text(text)) => {
            serde_json::from_str(text).map_err(|e| Error::Decode(e.to_string()))
        }
        (_, Frame::Close { .. }) => Err(Error::Decode("unexpected close frame".into())),
        (protocol, _) => Err(Error::Decode(format!(
            "frame kind does not match the {protocol:?} protocol"
        ))),
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
