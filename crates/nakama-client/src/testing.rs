//! Test helpers: fake HTTP and socket transports and JWT/response builders.
//!
//! Available with the `test-util` feature.

use crate::Error;
use crate::realtime::Envelope;
use crate::socket::{Protocol, codec};
use crate::transport::{
    BoxFuture, ConnectFuture, ConnectRequest, Frame, FrameSink, FrameStream, HttpRequest,
    HttpResponse, HttpTransport, SocketTransport,
};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

type Handler = dyn Fn(&HttpRequest) -> HttpResponse + Send + Sync + 'static;

/// An in-memory [`HttpTransport`] that records requests and answers with a handler.
pub struct FakeHttpTransport {
    handler: Box<Handler>,
    delay: Duration,
    requests: Mutex<Vec<HttpRequest>>,
}

impl FakeHttpTransport {
    /// Creates a fake that answers every request with `handler`.
    pub fn new(
        handler: impl Fn(&HttpRequest) -> HttpResponse + Send + Sync + 'static,
    ) -> Arc<FakeHttpTransport> {
        Arc::new(FakeHttpTransport {
            handler: Box::new(handler),
            delay: Duration::ZERO,
            requests: Mutex::new(Vec::new()),
        })
    }

    /// Returns a fake that waits `delay` before answering. Works on any
    /// executor, not only tokio.
    ///
    /// # Panics
    ///
    /// Panics if the fake is already shared, so call it right after [`Self::new`].
    pub fn with_delay(self: Arc<Self>, delay: Duration) -> Arc<Self> {
        let mut fake = Arc::try_unwrap(self)
            .unwrap_or_else(|_| panic!("with_delay must be called before the fake is shared"));
        fake.delay = delay;
        Arc::new(fake)
    }

    /// Requests received so far, in order.
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests
            .lock()
            .expect("requests lock poisoned")
            .clone()
    }
}

impl HttpTransport for FakeHttpTransport {
    fn send(&self, request: HttpRequest) -> BoxFuture<Result<HttpResponse, Error>> {
        let response = (self.handler)(&request);
        self.requests
            .lock()
            .expect("requests lock poisoned")
            .push(request);
        let delay = self.delay;
        Box::pin(async move {
            if !delay.is_zero() {
                futures_timer::Delay::new(delay).await;
            }
            Ok(response)
        })
    }
}

/// Builds a JSON [`HttpResponse`] with the given status.
pub fn json_response(status: u16, body: serde_json::Value) -> HttpResponse {
    HttpResponse {
        status,
        body: body.to_string().into_bytes(),
    }
}

/// Builds an unsigned `header.payload.signature` JWT with the claims Nakama
/// sets: `uid`, `usn`, `exp` and `vrs`.
pub fn fake_jwt(user_id: &str, username: &str, exp_unix: i64, vars: &[(&str, &str)]) -> String {
    let encode = |value: serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let vrs: serde_json::Map<String, serde_json::Value> = vars
        .iter()
        .map(|(k, v)| (k.to_string(), serde_json::Value::from(*v)))
        .collect();
    let header = encode(serde_json::json!({ "alg": "HS256", "typ": "JWT" }));
    let payload = encode(serde_json::json!({
        "uid": user_id, "usn": username, "exp": exp_unix, "vrs": vrs,
    }));
    format!("{header}.{payload}.{}", URL_SAFE_NO_PAD.encode("signature"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::HttpMethod;

    fn get(url: &str) -> HttpRequest {
        HttpRequest {
            method: HttpMethod::Get,
            url: url.into(),
            headers: vec![],
            body: None,
            timeout: Duration::from_secs(1),
        }
    }

    #[test]
    fn fake_jwt_encodes_claims() {
        let jwt = fake_jwt("u1", "bob", 1234, &[("k", "v")]);
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let payload = URL_SAFE_NO_PAD.decode(parts[1]).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        assert_eq!(claims["uid"], "u1");
        assert_eq!(claims["usn"], "bob");
        assert_eq!(claims["exp"], 1234);
        assert_eq!(claims["vrs"]["k"], "v");
    }

    #[test]
    fn fake_transport_records_requests_and_answers() {
        let fake = FakeHttpTransport::new(|_| json_response(201, serde_json::json!({"a": 1})));
        let response = futures_executor_block_on(fake.send(get("http://x/y")));
        let response = response.unwrap();
        assert_eq!(response.status, 201);
        assert_eq!(response.body, br#"{"a":1}"#);
        assert_eq!(fake.requests()[0].url, "http://x/y");
    }

    #[tokio::test]
    async fn fake_transport_delays_response() {
        let fake = FakeHttpTransport::new(|_| json_response(200, serde_json::json!({})))
            .with_delay(Duration::from_millis(100));
        let started = std::time::Instant::now();
        fake.send(get("http://x")).await.unwrap();
        assert!(started.elapsed() >= Duration::from_millis(100));
    }

    fn futures_executor_block_on<T>(future: BoxFuture<T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }
}

type Responder = dyn Fn(&Envelope) -> Vec<Envelope> + Send + Sync + 'static;
type FrameSender = tokio::sync::mpsc::UnboundedSender<Result<Frame, Error>>;

#[derive(Default)]
struct SocketState {
    responder: Option<Box<Responder>>,
    sent: Vec<Frame>,
    sink_closes: usize,
    connects: Vec<ConnectRequest>,
    fail_next: VecDeque<Error>,
    delay_next: Option<Duration>,
    server: Option<FrameSender>,
    stall_writes: bool,
}

/// An in-memory [`SocketTransport`] for tests of the realtime socket.
///
/// It records what the client sends, answers through an optional responder and
/// lets a test push frames, close the connection or break it.
pub struct FakeSocketTransport {
    shared: Arc<SocketShared>,
}

struct SocketShared {
    protocol: Protocol,
    state: Mutex<SocketState>,
}

impl FakeSocketTransport {
    /// Creates a fake that speaks `protocol`.
    pub fn new(protocol: Protocol) -> Arc<FakeSocketTransport> {
        Arc::new(FakeSocketTransport {
            shared: Arc::new(SocketShared {
                protocol,
                state: Mutex::new(SocketState::default()),
            }),
        })
    }

    fn state(&self) -> std::sync::MutexGuard<'_, SocketState> {
        self.shared.state()
    }

    /// Sets the responder. Its replies are pushed to the client after each
    /// envelope the client sends.
    pub fn on_send(&self, responder: impl Fn(&Envelope) -> Vec<Envelope> + Send + Sync + 'static) {
        self.state().responder = Some(Box::new(responder));
    }

    /// Frames the client sent, in order, including close frames.
    pub fn sent_frames(&self) -> Vec<Frame> {
        self.state().sent.clone()
    }

    /// Envelopes the client sent, in order. Frames that do not decode are skipped.
    pub fn sent(&self) -> Vec<Envelope> {
        let frames = self.sent_frames();
        frames
            .iter()
            .filter_map(|frame| codec::decode(self.shared.protocol, frame).ok())
            .collect()
    }

    /// Pushes `envelope` to the client, encoded in the fake's protocol.
    ///
    /// # Panics
    ///
    /// Panics if the envelope cannot be encoded.
    pub fn push(&self, envelope: Envelope) {
        let frame = codec::encode(self.shared.protocol, &envelope).expect("envelope must encode");
        self.push_frame(frame);
    }

    /// Pushes a raw frame to the client. Does nothing without an open connection.
    pub fn push_frame(&self, frame: Frame) {
        if let Some(server) = &self.state().server {
            let _ = server.send(Ok(frame));
        }
    }

    /// Sends a close frame to the client, then ends its stream.
    pub fn close_from_server(&self, code: u16, reason: &str) {
        let mut state = self.state();
        if let Some(server) = state.server.take() {
            let _ = server.send(Ok(Frame::Close {
                code,
                reason: reason.to_owned(),
            }));
        }
    }

    /// Breaks the connection: the client's stream yields
    /// `Err(Error::Transport(..))`, then ends.
    pub fn break_connection(&self) {
        let mut state = self.state();
        if let Some(server) = state.server.take() {
            let _ = server.send(Err(Error::Transport("connection broken".into())));
        }
    }

    /// Makes the next `connect` fail with `error`. Calling it again queues
    /// another failure for the connect after that.
    pub fn fail_next_connect(&self, error: Error) {
        self.state().fail_next.push_back(error);
    }

    /// Makes the next `connect` wait `delay` (tokio time) before it opens. A
    /// delay longer than the request's timeout gives `Error::Timeout`.
    pub fn delay_next_connect(&self, delay: Duration) {
        self.state().delay_next = Some(delay);
    }

    /// From now on the client's write half never becomes ready: a write
    /// waits forever, as when the peer stopped reading and the buffers are
    /// full.
    pub fn stall_writes(&self) {
        self.state().stall_writes = true;
    }

    /// Connect requests received so far, in order.
    pub fn connects(&self) -> Vec<ConnectRequest> {
        self.state().connects.clone()
    }

    /// How many times the client closed a connection's write half
    /// (`Sink::poll_close`). A close writes no frame of its own.
    pub fn sink_closes(&self) -> usize {
        self.state().sink_closes
    }
}

/// The client's write half of a fake connection: it records each frame and
/// each close.
struct FakeSink(Arc<SocketShared>);

impl futures_sink::Sink<Frame> for FakeSink {
    type Error = Error;

    fn poll_ready(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        if self.0.state().stall_writes {
            // No waker is kept, on purpose: nothing will ever wake it.
            return Poll::Pending;
        }
        Poll::Ready(Ok(()))
    }

    fn start_send(self: Pin<&mut Self>, frame: Frame) -> Result<(), Error> {
        self.0.record_sent(frame);
        Ok(())
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Poll::Ready(Ok(()))
    }

    fn poll_close(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Result<(), Error>> {
        self.0.state().sink_closes += 1;
        Poll::Ready(Ok(()))
    }
}

impl SocketShared {
    fn state(&self) -> std::sync::MutexGuard<'_, SocketState> {
        self.state.lock().expect("socket state lock poisoned")
    }

    fn record_sent(&self, frame: Frame) {
        let mut state = self.state();
        let replies = match (&state.responder, codec::decode(self.protocol, &frame)) {
            (Some(responder), Ok(envelope)) => responder(&envelope),
            _ => Vec::new(),
        };
        state.sent.push(frame);
        if let Some(server) = &state.server {
            for reply in replies {
                let reply = codec::encode(self.protocol, &reply).expect("reply must encode");
                let _ = server.send(Ok(reply));
            }
        }
    }

    fn open(&self, request: ConnectRequest) -> Result<(Duration, Duration), Error> {
        let mut state = self.state();
        let timeout = request.timeout;
        state.connects.push(request);
        match state.fail_next.pop_front() {
            Some(error) => Err(error),
            None => Ok((state.delay_next.take().unwrap_or(Duration::ZERO), timeout)),
        }
    }
}

impl SocketTransport for FakeSocketTransport {
    fn connect(&self, request: ConnectRequest) -> ConnectFuture {
        let fake = Arc::clone(&self.shared);
        Box::pin(async move {
            let (delay, timeout) = fake.open(request)?;
            if !delay.is_zero() {
                tokio::time::timeout(timeout, tokio::time::sleep(delay))
                    .await
                    .map_err(|_| Error::Timeout)?;
            }
            let (server, mut client) = tokio::sync::mpsc::unbounded_channel();
            fake.state().server = Some(server);
            let sink = FakeSink(Arc::clone(&fake));
            let stream = futures_util::stream::poll_fn(move |cx| client.poll_recv(cx));
            Ok((Box::pin(sink) as FrameSink, Box::pin(stream) as FrameStream))
        })
    }
}

#[cfg(test)]
mod socket_tests {
    use super::*;
    use crate::realtime::{Envelope, Ping, Pong, envelope};
    use crate::socket::Protocol;
    use crate::transport::{ConnectRequest, Frame, SocketTransport};
    use futures_util::{SinkExt, StreamExt};

    fn request() -> ConnectRequest {
        ConnectRequest {
            url: "ws://h:1/ws?token=T".into(),
            tls: None,
            timeout: Duration::from_secs(1),
        }
    }

    fn ping(cid: &str) -> Envelope {
        Envelope {
            cid: cid.into(),
            message: Some(envelope::Message::Ping(Ping {})),
        }
    }

    #[tokio::test]
    async fn fake_socket_replies_through_responder_and_records_sent() {
        let fake = FakeSocketTransport::new(Protocol::Protobuf);
        fake.on_send(|e| match e.message {
            Some(envelope::Message::Ping(_)) => vec![Envelope {
                cid: e.cid.clone(),
                message: Some(envelope::Message::Pong(Pong {})),
            }],
            _ => vec![],
        });
        let (mut sink, mut stream) = fake.connect(request()).await.unwrap();
        let frame = crate::socket::codec::encode(Protocol::Protobuf, &ping("3")).unwrap();
        sink.send(frame).await.unwrap();
        let reply = stream.next().await.unwrap().unwrap();
        let decoded = crate::socket::codec::decode(Protocol::Protobuf, &reply).unwrap();
        assert_eq!(decoded.cid, "3");
        assert!(matches!(decoded.message, Some(envelope::Message::Pong(_))));
        assert_eq!(fake.sent(), vec![ping("3")]);
        assert_eq!(fake.sent_frames().len(), 1);
        assert_eq!(fake.connects().len(), 1);
        assert_eq!(fake.sink_closes(), 0);
        sink.close().await.unwrap();
        assert_eq!(fake.sink_closes(), 1);
        assert_eq!(fake.sent_frames().len(), 1, "a close writes no frame");
    }

    #[tokio::test]
    async fn fake_socket_pushes_closes_and_breaks() {
        let fake = FakeSocketTransport::new(Protocol::Json);
        let (_sink, mut stream) = fake.connect(request()).await.unwrap();
        fake.push(ping("1"));
        fake.push_frame(Frame::Text("x".into()));
        fake.close_from_server(1000, "bye");
        assert!(matches!(stream.next().await, Some(Ok(Frame::Text(_)))));
        assert_eq!(
            stream.next().await.unwrap().unwrap(),
            Frame::Text("x".into())
        );
        assert_eq!(
            stream.next().await.unwrap().unwrap(),
            Frame::Close {
                code: 1000,
                reason: "bye".into()
            }
        );
        assert!(stream.next().await.is_none());

        let (_sink, mut stream) = fake.connect(request()).await.unwrap();
        fake.break_connection();
        assert!(matches!(
            stream.next().await,
            Some(Err(Error::Transport(_)))
        ));
    }

    #[tokio::test]
    async fn fake_socket_fails_and_delays_the_next_connect() {
        let fake = FakeSocketTransport::new(Protocol::Protobuf);
        fake.fail_next_connect(Error::Timeout);
        assert_eq!(fake.connect(request()).await.err(), Some(Error::Timeout));
        assert!(fake.connect(request()).await.is_ok());

        fake.fail_next_connect(Error::Timeout);
        fake.fail_next_connect(Error::NotConnected);
        assert_eq!(fake.connect(request()).await.err(), Some(Error::Timeout));
        assert_eq!(
            fake.connect(request()).await.err(),
            Some(Error::NotConnected)
        );
        assert!(fake.connect(request()).await.is_ok());

        fake.delay_next_connect(Duration::from_secs(5));
        let started = std::time::Instant::now();
        let slow = ConnectRequest {
            timeout: Duration::from_millis(50),
            ..request()
        };
        assert_eq!(fake.connect(slow).await.err(), Some(Error::Timeout));
        assert!(started.elapsed() < Duration::from_secs(2));
    }
}
