//! Headless tests for the Bevy plugin.

use bevy::prelude::*;
use bevy_nakama::prelude::*;
use nakama_client::testing::{FakeHttpTransport, fake_jwt, json_response};
use nakama_client::transport::HttpRequest;
use nakama_client::{Client, ClientConfig};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const FAR_FUTURE: i64 = 4_102_444_800;

type Outcome = Result<Session, Error>;

#[derive(Resource, Default)]
struct Outcomes(HashMap<String, Outcome>);

fn requested_device_id(request: &HttpRequest) -> String {
    let body: serde_json::Value =
        serde_json::from_slice(request.body.as_deref().unwrap_or(b"{}")).unwrap();
    body["id"].as_str().unwrap_or("none").to_string()
}

fn echo_uid_fake() -> Arc<FakeHttpTransport> {
    FakeHttpTransport::new(|request| {
        let uid = requested_device_id(request);
        let token = fake_jwt(&uid, "bob", FAR_FUTURE, &[]);
        let refresh = fake_jwt(&uid, "bob", FAR_FUTURE + 60, &[]);
        json_response(
            200,
            serde_json::json!({"token": token, "refresh_token": refresh, "created": true}),
        )
    })
}

fn app_with(fake: Arc<FakeHttpTransport>) -> App {
    let client = Client::with_transport(ClientConfig::default(), fake);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, NakamaPlugin::from_client(client)))
        .init_resource::<Outcomes>();
    app
}

fn update_until(app: &mut App, cond: impl Fn(&mut App) -> bool) {
    for _ in 0..200 {
        app.update();
        if cond(app) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("condition not met within 200 frames");
}

fn spawn_login(commands: &mut Commands, nakama: &Nakama, device_id: &'static str) -> Entity {
    commands
        .spawn_nakama_task(nakama.authenticate_device(device_id, AuthOptions::default()))
        .observe(
            move |done: On<NakamaTaskDone<Session>>, mut out: ResMut<Outcomes>| {
                out.0.insert(device_id.to_string(), done.result.clone());
            },
        )
        .id()
}

#[derive(Resource)]
struct TaskEntity(Entity);

fn outcome_count(app: &mut App) -> usize {
    app.world().resource::<Outcomes>().0.len()
}

#[test]
fn task_result_reaches_observer() {
    let mut app = app_with(echo_uid_fake());
    app.add_systems(Startup, |mut commands: Commands, nakama: Res<Nakama>| {
        let entity = spawn_login(&mut commands, &nakama, "device-0001");
        commands.insert_resource(TaskEntity(entity));
    });
    update_until(&mut app, |app| outcome_count(app) == 1);
    app.update();

    let outcomes = &app.world().resource::<Outcomes>().0;
    let session = outcomes["device-0001"].as_ref().expect("login failed");
    assert_eq!(session.user_id(), "device-0001");
    let entity = app.world().resource::<TaskEntity>().0;
    assert!(
        app.world().get_entity(entity).is_err(),
        "task entity must be despawned"
    );
}

#[test]
fn task_error_reaches_observer() {
    let fake = FakeHttpTransport::new(|_| {
        json_response(401, serde_json::json!({"code": 16, "message": "bad key"}))
    });
    let mut app = app_with(fake);
    app.add_systems(Startup, |mut commands: Commands, nakama: Res<Nakama>| {
        spawn_login(&mut commands, &nakama, "device-0001");
    });
    update_until(&mut app, |app| outcome_count(app) == 1);

    let outcomes = &app.world().resource::<Outcomes>().0;
    assert!(matches!(
        outcomes["device-0001"],
        Err(Error::Api { status: 401, .. })
    ));
}

#[test]
fn two_tasks_are_not_confused() {
    let mut app = app_with(echo_uid_fake());
    app.add_systems(Startup, |mut commands: Commands, nakama: Res<Nakama>| {
        spawn_login(&mut commands, &nakama, "device-aaaa");
        spawn_login(&mut commands, &nakama, "device-bbbb");
    });
    update_until(&mut app, |app| outcome_count(app) == 2);

    let outcomes = &app.world().resource::<Outcomes>().0;
    for id in ["device-aaaa", "device-bbbb"] {
        assert_eq!(outcomes[id].as_ref().unwrap().user_id(), id);
    }
}

#[test]
fn slow_request_does_not_block_frame() {
    let fake = FakeHttpTransport::new(|_| {
        json_response(
            200,
            serde_json::json!({
                "token": fake_jwt("u1", "bob", FAR_FUTURE, &[]),
                "refresh_token": fake_jwt("u1", "bob", FAR_FUTURE, &[]),
            }),
        )
    })
    .with_delay(Duration::from_millis(300));
    let mut app = app_with(fake);
    app.add_systems(Startup, |mut commands: Commands, nakama: Res<Nakama>| {
        spawn_login(&mut commands, &nakama, "device-0001");
    });

    // A blocking implementation would complete about one frame while the
    // 300 ms request is pending. Counting frames instead of timing each one
    // keeps the test stable under slow (instrumented) builds.
    let started = Instant::now();
    let mut frames_while_pending = 0;
    while outcome_count(&mut app) == 0 {
        app.update();
        if outcome_count(&mut app) == 0 {
            frames_while_pending += 1;
        }
        std::thread::sleep(Duration::from_millis(5));
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "request never finished"
        );
    }
    assert!(started.elapsed() >= Duration::from_millis(250));
    assert!(
        frames_while_pending >= 10,
        "only {frames_while_pending} frames completed while the request was pending"
    );
}

#[test]
fn despawned_task_is_ignored() {
    let mut app = app_with(echo_uid_fake().with_delay(Duration::from_millis(100)));
    app.add_systems(Startup, |mut commands: Commands, nakama: Res<Nakama>| {
        let entity = spawn_login(&mut commands, &nakama, "device-0001");
        commands.insert_resource(TaskEntity(entity));
    });
    app.update();
    let entity = app.world().resource::<TaskEntity>().0;
    app.world_mut().despawn(entity);
    for _ in 0..40 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(outcome_count(&mut app), 0);
}

#[derive(Resource, Default)]
struct RefreshCount(usize);

#[test]
fn session_refreshed_message() {
    let fake = FakeHttpTransport::new(|_| {
        json_response(
            200,
            serde_json::json!({
                "token": fake_jwt("u1", "bob", FAR_FUTURE + 10, &[]),
                "refresh_token": fake_jwt("u1", "bob", FAR_FUTURE + 20, &[]),
            }),
        )
    });
    let mut app = app_with(fake);
    app.init_resource::<RefreshCount>().add_systems(
        Update,
        |mut reader: MessageReader<SessionRefreshed>, mut count: ResMut<RefreshCount>| {
            for message in reader.read() {
                assert_eq!(message.session.user_id(), "u1");
                count.0 += 1;
            }
        },
    );
    app.add_systems(Startup, |mut commands: Commands, nakama: Res<Nakama>| {
        let old = Session::restore(
            &fake_jwt("u1", "bob", FAR_FUTURE, &[]),
            &fake_jwt("u1", "bob", FAR_FUTURE, &[]),
        )
        .unwrap();
        commands.spawn_nakama_task(nakama.session_refresh(&old, HashMap::new()));
    });
    update_until(&mut app, |app| app.world().resource::<RefreshCount>().0 > 0);
    app.update();
    assert_eq!(app.world().resource::<RefreshCount>().0, 1);
}
