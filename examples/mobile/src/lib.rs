//! A `bevy_nakama` example app for Android, iOS and the desktop.
//!
//! It signs in with a new device id, connects the realtime socket, joins a
//! chat room and writes to it every few seconds. When the socket drops it
//! reconnects and rejoins the room. Each step is a [`status::Status`] line,
//! shown on screen and logged.
//!
//! The app setup follows Bevy's mobile example (`examples/mobile` at v0.20.1,
//! MIT OR Apache-2.0).

pub mod config;
mod flow;
pub mod reconnect;
pub mod status;

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{InstanceFlags, WgpuSettings};
use bevy::winit::WinitSettings;
use bevy_nakama::prelude::*;

/// Runs the app.
///
/// `#[bevy_main]` also exports it as the entry point that Android's
/// GameActivity loads. `main.rs` reuses it on the desktop and iOS.
#[bevy_main]
pub fn main() {
    App::new()
        .add_plugins((
            DefaultPlugins.set(window_plugin()).set(render_plugin()),
            NakamaPlugin::new(config::client_config()),
        ))
        // Between frames, wait for input or a short timeout, as Bevy's mobile
        // example does, to save battery. Socket messages are still read
        // within a second when the app is out of focus.
        .insert_resource(WinitSettings::mobile())
        .add_plugins((status::plugin, flow::plugin, reconnect::plugin))
        .run();
}

fn window_plugin() -> WindowPlugin {
    WindowPlugin {
        primary_window: Some(Window {
            title: "Nakama mobile example".to_owned(),
            #[cfg(any(target_os = "android", target_os = "ios"))]
            mode: bevy::window::WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
            ..default()
        }),
        ..default()
    }
}

/// The renderer, without wgpu's GPU object names.
///
/// Debug builds name every GPU object, and the Android emulator's Vulkan
/// driver crashes on the first name (in `vk_common_SetDebugUtilsObjectNameEXT`,
/// with `-gpu host` and with `-gpu swiftshader_indirect`).
fn render_plugin() -> RenderPlugin {
    let defaults = WgpuSettings::default();
    let settings = WgpuSettings {
        instance_flags: defaults.instance_flags.difference(InstanceFlags::DEBUG),
        ..defaults
    };
    RenderPlugin {
        render_creation: settings.into(),
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::settings::RenderCreation;

    #[test]
    fn the_renderer_names_no_gpu_objects() {
        let RenderCreation::Automatic(settings) = render_plugin().render_creation else {
            panic!("the renderer is created from wgpu settings");
        };
        assert!(!settings.instance_flags.contains(InstanceFlags::DEBUG));
    }
}

#[cfg(test)]
mod testing {
    use crate::status::StatusLog;
    use bevy::prelude::*;
    use bevy::time::TimeUpdateStrategy;
    use bevy_nakama::prelude::*;
    use std::time::Duration;

    /// A headless app whose frames come 1 s apart, as an out-of-focus window's
    /// do. The client is never connected, so no request reaches a server.
    pub(crate) fn slow_frame_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, NakamaPlugin::new(ClientConfig::default())))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)))
            .init_resource::<StatusLog>();
        app
    }
}
