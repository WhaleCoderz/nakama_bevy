//! Logs in with a device id, fetches the account and exits.
//!
//! Needs a Nakama server on `127.0.0.1:7350` (see `tests/server` in the repo)
//! and runs headless: `cargo run -p bevy_nakama --example login`.
//! Set `NAKAMA_DEVICE_ID` (10-128 characters) to use another device id.

use bevy::app::ScheduleRunnerPlugin;
use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy_nakama::nakama_client::api::Account;
use bevy_nakama::prelude::*;
use std::time::Duration;

const DEFAULT_DEVICE_ID: &str = "bevy-nakama-example-device";
const FRAME_TIME: Duration = Duration::from_millis(16);

fn main() -> AppExit {
    App::new()
        .add_plugins((
            MinimalPlugins.set(ScheduleRunnerPlugin::run_loop(FRAME_TIME)),
            LogPlugin::default(),
            NakamaPlugin::new(ClientConfig::default()),
        ))
        .add_systems(Startup, login)
        .run()
}

fn login(mut commands: Commands, nakama: Res<Nakama>) {
    let device_id =
        std::env::var("NAKAMA_DEVICE_ID").unwrap_or_else(|_| DEFAULT_DEVICE_ID.to_string());
    commands
        .spawn_nakama_task(nakama.authenticate_device(&device_id, AuthOptions::default()))
        .observe(on_logged_in);
}

fn on_logged_in(
    done: On<NakamaTaskDone<Session>>,
    nakama: Res<Nakama>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    match &done.result {
        Ok(session) => {
            info!("logged in as {}", session.user_id());
            commands
                .spawn_nakama_task(nakama.get_account(session))
                .observe(on_account);
        }
        Err(e) => {
            error!("login failed: {e}");
            exit.write(AppExit::error());
        }
    }
}

fn on_account(done: On<NakamaTaskDone<Account>>, mut exit: MessageWriter<AppExit>) {
    match &done.result {
        Ok(account) => {
            let username = account.user.as_ref().map_or("", |u| u.username.as_str());
            info!("username: {username}");
            exit.write(AppExit::Success);
        }
        Err(e) => {
            error!("get_account failed: {e}");
            exit.write(AppExit::error());
        }
    }
}
