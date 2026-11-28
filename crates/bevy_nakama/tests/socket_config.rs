//! `NakamaPlugin::with_socket_config` reaches the socket the plugin builds.

use bevy::prelude::*;
use bevy_nakama::prelude::*;
use nakama_client::testing::fake_jwt;
use std::io::Read;
use std::net::TcpListener;

const FAR_FUTURE: i64 = 4_102_444_800;

/// The first line of the HTTP upgrade request the plugin's socket sends to a
/// loopback listener once connected.
fn upgrade_request_line(socket_config: SocketConfig) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client_config = ClientConfig {
        host: "127.0.0.1".into(),
        port: listener.local_addr().unwrap().port(),
        ..ClientConfig::default()
    };
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        NakamaPlugin::new(client_config).with_socket_config(socket_config),
    ));
    let session = Session::restore(
        &fake_jwt("u1", "bob", FAR_FUTURE, &[]),
        &fake_jwt("u1", "bob", FAR_FUTURE + 60, &[]),
    )
    .unwrap();
    let future = app
        .world()
        .resource::<NakamaSocket>()
        .connect(&session, true);
    app.world_mut()
        .commands()
        .spawn_nakama_task(future)
        .observe(|_: On<NakamaTaskDone<()>>| {});
    app.update();

    let (mut stream, _) = listener.accept().unwrap();
    let mut buf = [0u8; 1024];
    let n = stream.read(&mut buf).unwrap();
    String::from_utf8_lossy(&buf[..n])
        .lines()
        .next()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn with_socket_config_reaches_the_plugin_socket() {
    let json = upgrade_request_line(SocketConfig {
        protocol: Protocol::Json,
        ..SocketConfig::default()
    });
    assert!(json.starts_with("GET /ws?"), "{json}");
    assert!(!json.contains("format=protobuf"), "{json}");

    let protobuf = upgrade_request_line(SocketConfig::default());
    assert!(protobuf.contains("format=protobuf"), "{protobuf}");
}
