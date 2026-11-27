use super::*;
use crate::{Error, GrpcCode};
use futures_util::{SinkExt, StreamExt};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_websockets::{CloseCode, Message, ServerBuilder};

fn request(url: String, timeout: Duration) -> ConnectRequest {
    ConnectRequest {
        url,
        tls: None,
        timeout,
    }
}

#[test]
fn upgrade_rejection_maps_status() {
    assert_eq!(
        upgrade_rejection(401),
        Error::Api {
            status: 401,
            code: GrpcCode::Unauthenticated,
            message: String::new()
        }
    );
    assert_eq!(
        upgrade_rejection(500),
        Error::Api {
            status: 500,
            code: GrpcCode::Unknown,
            message: String::new()
        }
    );
}

#[tokio::test]
async fn websockets_transport_round_trips_against_a_local_server() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (_, mut ws) = ServerBuilder::new().accept(stream).await.unwrap();
        let echo = ws.next().await.unwrap().unwrap();
        ws.send(echo).await.unwrap();
        ws.send(Message::text("hi")).await.unwrap();
        ws.send(Message::close(Some(CloseCode::NORMAL_CLOSURE), "bye"))
            .await
            .unwrap();
        while ws.next().await.is_some() {}
    });

    let url = format!("ws://127.0.0.1:{port}/ws?token=SECRET");
    let (mut sink, mut stream) = WebSocketsTransport
        .connect(request(url, Duration::from_secs(5)))
        .await
        .unwrap();
    sink.send(Frame::Binary(vec![1, 2, 3])).await.unwrap();
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        Frame::Binary(vec![1, 2, 3])
    );
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        Frame::Text("hi".into())
    );
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        Frame::Close {
            code: 1000,
            reason: "bye".into()
        }
    );
}

/// Accepts one WebSocket on `listener` and echoes its first message.
fn spawn_echo_server(listener: TcpListener) {
    tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (_, mut ws) = ServerBuilder::new().accept(stream).await.unwrap();
        let echo = ws.next().await.unwrap().unwrap();
        ws.send(echo).await.unwrap();
        while ws.next().await.is_some() {}
    });
}

async fn assert_echoes(conn: (FrameSink, FrameStream)) {
    let (mut sink, mut stream) = conn;
    sink.send(Frame::Binary(vec![7])).await.unwrap();
    assert_eq!(
        stream.next().await.unwrap().unwrap(),
        Frame::Binary(vec![7])
    );
}

/// QA Important 2: `localhost` may resolve to `::1` first, while the server
/// listens on 127.0.0.1 only. The socket must reach it, as HTTP does.
#[tokio::test]
async fn localhost_reaches_a_server_listening_on_ipv4_only() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    spawn_echo_server(listener);
    let url = format!("ws://localhost:{port}/ws?token=SECRET");
    let conn = WebSocketsTransport
        .connect(request(url, Duration::from_secs(5)))
        .await;
    assert_echoes(conn.expect("connect must succeed")).await;
}

/// A plain `ws` target on the loopback address.
fn loopback(port: u16) -> Target {
    Target {
        host: "127.0.0.1".into(),
        port,
        tls: false,
    }
}

/// A local address with nothing listening on it.
async fn closed_port() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    listener.local_addr().unwrap()
}

#[tokio::test]
async fn refused_address_falls_through_to_the_next() {
    let refused = closed_port().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let listening = listener.local_addr().unwrap();
    spawn_echo_server(listener);
    let url = format!("ws://127.0.0.1:{}/ws?token=SECRET", listening.port());
    let request = request(url, Duration::from_secs(5));
    let target = loopback(listening.port());
    let conn = open_on(&[refused, listening], &target, request).await;
    assert_echoes(conn.expect("connect must succeed")).await;
}

/// How long a probe connect may take before the accept queue counts as full.
const FILL_PROBE: Duration = Duration::from_millis(300);

/// A local address that drops every SYN, like a black-holed route: a
/// listener that never accepts, with its accept queue full. With
/// `tcp_abort_on_overflow` off (the default), Linux drops a SYN to a full
/// queue instead of refusing it, so no network or route is involved. Keep
/// the returned guard alive while the address is in use.
async fn black_hole() -> (SocketAddr, (TcpListener, Vec<TcpStream>)) {
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let listener = socket.listen(1).unwrap();
    let addr = listener.local_addr().unwrap();
    let mut queued = Vec::new();
    for _ in 0..16 {
        match tokio::time::timeout(FILL_PROBE, TcpStream::connect(addr)).await {
            Ok(stream) => queued.push(stream.expect("the queue refused instead of dropping")),
            Err(_) => return (addr, (listener, queued)),
        }
    }
    panic!("the accept queue never filled");
}

/// Ruling R14: a first address that drops packets must not use up the
/// connect timeout. The next address starts after the attempt delay.
#[tokio::test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "needs Linux accept-queue drop semantics"
)]
async fn black_holed_address_is_raced_after_the_attempt_delay() {
    let (silent, _guard) = black_hole().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let listening = listener.local_addr().unwrap();
    spawn_echo_server(listener);
    let url = format!("ws://127.0.0.1:{}/ws?token=SECRET", listening.port());
    let request = request(url, Duration::from_secs(10));
    let addrs = [silent, listening];
    let started = tokio::time::Instant::now();
    let target = loopback(listening.port());
    let conn = open_on(&addrs, &target, request);
    let conn = tokio::time::timeout(Duration::from_secs(5), conn).await;
    let elapsed = started.elapsed();
    let conn = conn.expect("the black hole used up the timeout");
    assert_echoes(conn.expect("connect must succeed")).await;
    let delay = dial::CONNECTION_ATTEMPT_DELAY;
    let about_the_delay = delay..delay + Duration::from_secs(1);
    assert!(about_the_delay.contains(&elapsed), "{elapsed:?}");
}

/// With nothing but black holes, the connect timeout still ends the connect.
#[tokio::test]
#[cfg_attr(
    not(target_os = "linux"),
    ignore = "needs Linux accept-queue drop semantics"
)]
async fn black_holes_only_hit_the_connect_timeout() {
    let (silent, _guard) = black_hole().await;
    let url = format!("ws://127.0.0.1:{}/ws?token=SECRET", silent.port());
    let result = WebSocketsTransport
        .connect(request(url, Duration::from_millis(300)))
        .await;
    assert_eq!(result.err(), Some(Error::Timeout));
}

/// The error is what dialling the last address alone gives, since its
/// attempt fails last, and has no token.
#[tokio::test]
async fn every_address_refused_returns_the_last_error_without_the_token() {
    let first = closed_port().await;
    let last = closed_port().await;
    let expected = TcpStream::connect(last).await.unwrap_err().to_string();
    let url = format!("ws://127.0.0.1:{}/ws?token=SECRET", last.port());
    let request = request(url, Duration::from_secs(5));
    let target = loopback(last.port());
    let error = open_on(&[first, last], &target, request).await.err();
    let error = error.expect("connect must fail");
    assert_eq!(error, Error::Transport(expected));
    let text = format!("{error:?} {error}");
    assert!(!text.contains("SECRET"), "{text}");
}

/// A label longer than DNS allows (63 octets) fails to resolve without a
/// network query, so the resolve error is reached deterministically.
#[tokio::test]
async fn unresolvable_host_keeps_the_library_error() {
    let url = format!("ws://{}.example:7350/ws?token=SECRET", "a".repeat(64));
    let result = WebSocketsTransport
        .connect(request(url, Duration::from_secs(5)))
        .await;
    let expected = tokio_websockets::Error::CannotResolveHost.to_string();
    assert_eq!(result.err(), Some(Error::Transport(expected)));
}

#[test]
fn target_reads_the_url_as_the_library_does() {
    let ipv6 = target("ws://[::1]:7350/ws?token=SECRET");
    let expected = Target {
        host: "::1".into(),
        port: 7350,
        tls: false,
    };
    assert_eq!(ipv6, Ok(expected));
    let secure = Target {
        host: "example.com".into(),
        port: 443,
        tls: true,
    };
    let default_port = target("wss://example.com/ws?token=SECRET");
    assert_eq!(default_port.as_ref(), Ok(&secure));
    let upper_case = target("WSS://example.com/ws?token=SECRET");
    assert_eq!(upper_case, Ok(secure));
    let scheme = target("http://example.com:80/ws?token=SECRET");
    let unsupported = tokio_websockets::Error::UnsupportedScheme.to_string();
    assert_eq!(scheme, Err(Error::Transport(unsupported)));
    let invalid = target("ws://exa mple.com/ws?token=SECRET");
    assert_eq!(invalid, Err(Error::Transport("invalid socket URL".into())));
}

/// Ruling R21: tokio-websockets never checks the scheme, so TLS must come
/// from the parsed URL. An upper-case `WSS://` must send a TLS ClientHello,
/// never the plaintext upgrade with the token.
#[tokio::test]
async fn upper_case_wss_scheme_uses_tls() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut received = Vec::new();
        let mut buf = [0u8; 4096];
        let idle = Duration::from_millis(200);
        // Takes what the client sends, then hangs up, so the connect fails.
        while let Ok(Ok(read @ 1..)) = tokio::time::timeout(idle, stream.read(&mut buf)).await {
            received.extend_from_slice(&buf[..read]);
        }
        received
    });
    let url = format!("WSS://127.0.0.1:{port}/ws?token=SECRET");
    let result = WebSocketsTransport
        .connect(request(url, Duration::from_secs(5)))
        .await;
    let received = server.await.unwrap();

    assert!(result.is_err(), "connect must fail");
    let leaked = received.windows(6).any(|bytes| bytes == b"SECRET");
    assert!(!leaked, "{}", String::from_utf8_lossy(&received));
    const TLS_HANDSHAKE_RECORD: u8 = 0x16;
    assert_eq!(received.first(), Some(&TLS_HANDSHAKE_RECORD));
}

#[tokio::test]
async fn upgrade_refusal_becomes_an_api_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf).await;
        stream
            .write_all(b"HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\n\r\n")
            .await
            .unwrap();
    });
    let url = format!("ws://127.0.0.1:{port}/ws?token=SECRET");
    let result = WebSocketsTransport
        .connect(request(url, Duration::from_secs(5)))
        .await;
    let error = result.err().expect("connect must fail");
    assert_eq!(error, upgrade_rejection(401));
}

#[tokio::test]
async fn silent_server_hits_the_connect_timeout() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (_stream, _) = listener.accept().await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
    });
    let url = format!("ws://127.0.0.1:{port}/ws?token=SECRET");
    let result = WebSocketsTransport
        .connect(request(url, Duration::from_millis(100)))
        .await;
    assert_eq!(result.err(), Some(Error::Timeout));
}

#[tokio::test]
async fn connect_errors_never_mention_the_token() {
    let url = "ws://127.0.0.1:1/ws?token=SECRET".to_owned();
    let result = WebSocketsTransport
        .connect(request(url, Duration::from_secs(5)))
        .await;
    let text = format!("{:?}", result.err().expect("connect must fail"));
    assert!(!text.contains("SECRET"), "{text}");
}

/// Games pass the TLS config they give HTTP, which may offer `h2`. An
/// upgrade needs HTTP/1.1, so ALPN must offer only that.
#[test]
fn upgrade_tls_offers_only_http_1_1_over_alpn() {
    let offered = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    let mut config = crate::tls::client_config().unwrap();
    config.alpn_protocols = offered.clone();
    let shared = Arc::new(config);
    let upgrade = upgrade_tls(Arc::clone(&shared));
    assert_eq!(upgrade.alpn_protocols, [b"http/1.1".to_vec()]);
    assert_eq!(
        shared.alpn_protocols, offered,
        "the caller's config changed"
    );
}

#[test]
fn upgrade_tls_without_alpn_is_used_as_is() {
    let shared = Arc::new(crate::tls::client_config().unwrap());
    let upgrade = upgrade_tls(Arc::clone(&shared));
    assert!(Arc::ptr_eq(&shared, &upgrade));
}
