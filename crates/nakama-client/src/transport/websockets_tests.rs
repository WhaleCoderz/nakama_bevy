use super::*;
use crate::{Error, GrpcCode};
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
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
