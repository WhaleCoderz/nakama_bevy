//! Headless tests for the realtime socket in the Bevy plugin.

use bevy::log::tracing::{self, Event, Subscriber, field::Field};
use bevy::log::tracing_subscriber::{self, Layer, layer::Context, layer::SubscriberExt};
use bevy::prelude::*;
use bevy::window::AppLifecycle;
use bevy_nakama::nakama_client::realtime::{self, Envelope, envelope::Message as Wire};
use bevy_nakama::prelude::*;
use nakama_client::testing::{FakeHttpTransport, FakeSocketTransport, fake_jwt, json_response};
use nakama_client::{Client, ClientConfig, RealtimeEvent};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

const FAR_FUTURE: i64 = 4_102_444_800;

struct Harness {
    app: App,
    fake: Arc<FakeSocketTransport>,
    socket: Socket,
    session: Session,
    /// Keeps the client's runtime, and so the socket driver, alive.
    _client: Client,
}

use bevy_nakama::nakama_client::Socket;

#[derive(Resource)]
struct Seen<T>(Vec<T>);

impl<T> Default for Seen<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

fn collect<T: Message + Clone>(mut reader: MessageReader<T>, mut seen: ResMut<Seen<T>>) {
    seen.0.extend(reader.read().cloned());
}

fn track<T: Message + Clone>(app: &mut App) {
    app.init_resource::<Seen<T>>()
        .add_systems(Update, collect::<T>);
}

/// A fake server that answers pings and match creates.
fn fake_server() -> Arc<FakeSocketTransport> {
    let fake = FakeSocketTransport::new(Protocol::Protobuf);
    fake.on_send(|sent| match sent.message {
        Some(Wire::Ping(_)) => vec![reply(&sent.cid, Wire::Pong(realtime::Pong {}))],
        Some(Wire::MatchCreate(_)) => vec![reply(
            &sent.cid,
            Wire::Match(realtime::Match {
                match_id: "m1".into(),
                ..Default::default()
            }),
        )],
        _ => vec![],
    });
    fake
}

fn harness() -> Harness {
    harness_with(SocketConfig::default())
}

/// Like [`harness`], with the socket built from `config` and no heartbeat.
fn harness_with(config: SocketConfig) -> Harness {
    let http = FakeHttpTransport::new(|_| json_response(404, serde_json::json!({})));
    let client = Client::with_transport(ClientConfig::default(), http);
    let fake = fake_server();
    // No heartbeat, so every ping a test counts is one the plugin sent.
    let config = SocketConfig {
        heartbeat_interval: None,
        ..config
    };
    let socket = client.create_socket_with_transport(config, fake.clone());
    let session = Session::restore(
        &fake_jwt("u1", "bob", FAR_FUTURE, &[]),
        &fake_jwt("u1", "bob", FAR_FUTURE + 60, &[]),
    )
    .unwrap();
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        NakamaPlugin::from_client(client.clone()).with_socket(socket.clone()),
    ));
    track::<SocketConnected>(&mut app);
    track::<SocketDisconnected>(&mut app);
    track::<SocketError>(&mut app);
    track::<MatchDataReceived>(&mut app);
    track::<MatchPresenceChanged>(&mut app);
    track::<MatchmakerMatched>(&mut app);
    track::<NotificationsReceived>(&mut app);
    track::<StatusPresenceChanged>(&mut app);
    track::<ChannelMessageReceived>(&mut app);
    track::<ChannelPresenceChanged>(&mut app);
    track::<StreamDataReceived>(&mut app);
    track::<StreamPresenceChanged>(&mut app);
    track::<PartyJoined>(&mut app);
    track::<PartyLeaderChanged>(&mut app);
    track::<PartyClosed>(&mut app);
    track::<PartyJoinRequested>(&mut app);
    track::<PartyMatchmakerTicketReceived>(&mut app);
    track::<PartyDataReceived>(&mut app);
    track::<PartyPresenceChanged>(&mut app);
    track::<PartyUpdated>(&mut app);
    Harness {
        app,
        fake,
        socket,
        session,
        _client: client,
    }
}

fn reply(cid: &str, message: Wire) -> Envelope {
    Envelope {
        cid: cid.into(),
        message: Some(message),
    }
}

fn update_until(app: &mut App, cond: impl Fn(&App) -> bool) {
    for _ in 0..400 {
        app.update();
        if cond(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("condition not met within 400 frames");
}

fn seen<T: Send + Sync + 'static>(app: &App) -> usize {
    app.world().resource::<Seen<T>>().0.len()
}

fn connect(h: &mut Harness) {
    let future = h.socket.connect(&h.session, true);
    h.app
        .world_mut()
        .commands()
        .spawn_nakama_task(future)
        .observe(|_: On<NakamaTaskDone<()>>| {});
    update_until(&mut h.app, |app| seen::<SocketConnected>(app) == 1);
}

#[test]
fn minimal_plugins_app_builds_without_window_plugin() {
    let mut h = harness();
    h.app.update();
}

#[test]
fn connect_through_task_bridge_emits_socket_connected() {
    let mut h = harness();
    connect(&mut h);
    assert!(h.socket.is_connected());
}

#[test]
fn each_event_becomes_its_message() {
    let mut h = harness();
    connect(&mut h);
    for message in [
        Wire::Error(realtime::Error::default()),
        Wire::MatchData(realtime::MatchData::default()),
        Wire::MatchPresenceEvent(realtime::MatchPresenceEvent::default()),
        Wire::MatchmakerMatched(realtime::MatchmakerMatched::default()),
        Wire::Notifications(realtime::Notifications::default()),
        Wire::StatusPresenceEvent(realtime::StatusPresenceEvent::default()),
    ] {
        h.fake.push(reply("", message));
    }
    update_until(&mut h.app, |app| seen::<StatusPresenceChanged>(app) == 1);
    let app = &h.app;
    assert_eq!(seen::<SocketError>(app), 1);
    assert_eq!(seen::<MatchDataReceived>(app), 1);
    assert_eq!(seen::<MatchPresenceChanged>(app), 1);
    assert_eq!(seen::<MatchmakerMatched>(app), 1);
    assert_eq!(seen::<NotificationsReceived>(app), 1);
}

#[test]
fn each_chat_party_and_stream_event_becomes_its_message() {
    let mut h = harness();
    connect(&mut h);
    for message in [
        Wire::ChannelMessage(Default::default()),
        Wire::ChannelPresenceEvent(Default::default()),
        Wire::StreamData(Default::default()),
        Wire::StreamPresenceEvent(Default::default()),
        Wire::Party(Default::default()),
        Wire::PartyLeader(Default::default()),
        Wire::PartyClose(Default::default()),
        Wire::PartyJoinRequest(Default::default()),
        Wire::PartyMatchmakerTicket(Default::default()),
        Wire::PartyData(Default::default()),
        Wire::PartyPresenceEvent(Default::default()),
        Wire::PartyUpdate(Default::default()),
    ] {
        h.fake.push(reply("", message));
    }
    update_until(&mut h.app, |app| seen::<PartyUpdated>(app) == 1);
    let app = &h.app;
    assert_eq!(seen::<ChannelMessageReceived>(app), 1);
    assert_eq!(seen::<ChannelPresenceChanged>(app), 1);
    assert_eq!(seen::<StreamDataReceived>(app), 1);
    assert_eq!(seen::<StreamPresenceChanged>(app), 1);
    assert_eq!(seen::<PartyJoined>(app), 1);
    assert_eq!(seen::<PartyLeaderChanged>(app), 1);
    assert_eq!(seen::<PartyClosed>(app), 1);
    assert_eq!(seen::<PartyJoinRequested>(app), 1);
    assert_eq!(seen::<PartyMatchmakerTicketReceived>(app), 1);
    assert_eq!(seen::<PartyDataReceived>(app), 1);
    assert_eq!(seen::<PartyPresenceChanged>(app), 1);
}

#[test]
fn server_close_emits_socket_disconnected_with_info() {
    let mut h = harness();
    connect(&mut h);
    h.fake.close_from_server(1000, "bye");
    update_until(&mut h.app, |app| seen::<SocketDisconnected>(app) == 1);
    let info = &h.app.world().resource::<Seen<SocketDisconnected>>().0[0].0;
    assert_eq!(
        *info,
        DisconnectInfo {
            code: 1000,
            reason: "bye".into(),
            remote: true
        }
    );
}

fn pings(h: &Harness) -> usize {
    h.fake
        .sent()
        .iter()
        .filter(|e| matches!(e.message, Some(Wire::Ping(_))))
        .count()
}

/// Writes each lifecycle state in a frame of its own, as a windowing backend
/// does.
fn lifecycle(h: &mut Harness, states: &[AppLifecycle]) {
    for state in states {
        h.app.world_mut().write_message(*state);
        h.app.update();
    }
}

/// Returns once every frame queued so far has gone out. Frames leave in call
/// order, so once a later request is answered, every earlier one was sent.
fn flush(h: &Harness) {
    bevy::tasks::block_on(h.socket.create_match("")).unwrap();
}

/// QA 2 Important 1: bevy_winit 0.20.1 never sends `WillResume`. It goes from
/// `Suspended` straight to `Running`.
#[test]
fn running_after_suspended_sends_one_ping() {
    let mut h = harness();
    connect(&mut h);
    lifecycle(&mut h, &[AppLifecycle::Suspended, AppLifecycle::Running]);
    flush(&h);
    assert_eq!(pings(&h), 1);
}

/// bevy_winit starts the app with `Idle`, then `Running`: that is no resume.
#[test]
fn running_without_a_suspend_sends_no_ping() {
    let mut h = harness();
    connect(&mut h);
    lifecycle(&mut h, &[AppLifecycle::Running]);
    flush(&h);
    assert_eq!(pings(&h), 0);
}

/// A backend that sends both `WillResume` and `Running` gets one ping.
#[test]
fn will_resume_then_running_sends_one_ping() {
    let mut h = harness();
    connect(&mut h);
    let states = [
        AppLifecycle::Suspended,
        AppLifecycle::WillResume,
        AppLifecycle::Running,
    ];
    lifecycle(&mut h, &states);
    flush(&h);
    assert_eq!(pings(&h), 1);
}

/// Nothing goes out without a connection, so the count needs no wait.
#[test]
fn resume_while_disconnected_sends_nothing() {
    let mut h = harness();
    lifecycle(&mut h, &[AppLifecycle::Suspended, AppLifecycle::Running]);
    assert_eq!(pings(&h), 0);
}

#[derive(Resource, Default)]
struct Created(Option<Result<realtime::Match, Error>>);

#[test]
fn socket_request_result_reaches_the_task_entity() {
    let mut h = harness();
    connect(&mut h);
    h.app.init_resource::<Created>();
    let future = h.socket.create_match("");
    h.app
        .world_mut()
        .commands()
        .spawn_nakama_task(future)
        .observe(
            |done: On<NakamaTaskDone<realtime::Match>>, mut out: ResMut<Created>| {
                out.0 = Some(done.result.clone());
            },
        );
    update_until(&mut h.app, |app| {
        app.world().resource::<Created>().0.is_some()
    });
    let created = h.app.world().resource::<Created>().0.clone().unwrap();
    assert_eq!(created.unwrap().match_id, "m1");
}

#[derive(Resource, Default)]
struct SameFrame(bool);

fn read_after_nakama(mut reader: MessageReader<MatchDataReceived>, mut out: ResMut<SameFrame>) {
    out.0 |= reader.read().count() > 0;
}

#[test]
fn game_system_can_run_after_nakama_systems() {
    let mut h = harness();
    connect(&mut h);
    h.app
        .init_resource::<SameFrame>()
        .add_systems(PreUpdate, read_after_nakama.after(NakamaSystems));
    h.fake
        .push(reply("", Wire::MatchData(realtime::MatchData::default())));
    update_until(&mut h.app, |app| app.world().resource::<SameFrame>().0);
}

/// Collects the `message` field of every warning, from any thread.
struct WarnCapture(Arc<Mutex<Vec<String>>>);

impl<S: Subscriber> Layer<S> for WarnCapture {
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        if *event.metadata().level() != tracing::Level::WARN {
            return;
        }
        struct Message(String);
        impl tracing::field::Visit for Message {
            fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
                if field.name() == "message" {
                    self.0 = format!("{value:?}");
                }
            }
        }
        let mut message = Message(String::new());
        event.record(&mut message);
        self.0.lock().unwrap().push(message.0);
    }
}

/// Returns once `probe` has yielded the last pushed event, so the driver has
/// broadcast every earlier one too.
fn wait_for_party_update(probe: &mut Receiver<RealtimeEvent>) {
    for _ in 0..400 {
        match probe.try_recv() {
            Ok(RealtimeEvent::PartyUpdate(_)) => return,
            Ok(_) | Err(TryRecvError::Lagged(_)) => {}
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
    panic!("the probe never saw the last event");
}

#[test]
fn lagging_receiver_logs_a_warning_and_keeps_forwarding() {
    let warnings = Arc::new(Mutex::new(Vec::new()));
    // Global, because Bevy may run the forwarder on any worker thread. This is
    // the only test in this binary that installs a subscriber.
    tracing::subscriber::set_global_default(
        tracing_subscriber::registry().with(WarnCapture(warnings.clone())),
    )
    .unwrap();

    let mut h = harness_with(SocketConfig {
        event_capacity: 2,
        ..SocketConfig::default()
    });
    connect(&mut h);
    let mut probe = h.socket.events();
    for _ in 0..4 {
        h.fake
            .push(reply("", Wire::Notifications(Default::default())));
    }
    h.fake
        .push(reply("", Wire::PartyUpdate(Default::default())));
    // No app update runs until the driver has broadcast all five events, so
    // the plugin's two-slot receiver falls behind.
    wait_for_party_update(&mut probe);
    update_until(&mut h.app, |app| seen::<PartyUpdated>(app) == 1);

    let warnings = warnings.lock().unwrap();
    let missed = warnings
        .iter()
        .find_map(|w| {
            w.strip_prefix("missed ")?
                .strip_suffix(" realtime socket events")
        })
        .unwrap_or_else(|| panic!("no lag warning in {warnings:?}"));
    assert!(missed.parse::<u64>().unwrap() > 0, "{missed}");
}
