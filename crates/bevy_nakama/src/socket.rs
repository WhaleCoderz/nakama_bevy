//! The realtime socket as a Bevy resource, its event forwarder and the mobile
//! lifecycle hook.

use crate::realtime_messages::*;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::IoTaskPool;
use bevy::window::AppLifecycle;
use nakama_client::{RealtimeEvent, Socket};
use std::ops::Deref;
use tokio::sync::broadcast::{Receiver, error::TryRecvError};

/// The realtime [`Socket`], available as a Bevy resource. Derefs to the socket.
///
/// Connect and send through [`spawn_nakama_task`](crate::NakamaCommandsExt::spawn_nakama_task),
/// for example `commands.spawn_nakama_task(socket.connect(&session, true))`.
///
/// Frames leave in the order the methods are called, not the order the
/// futures are polled. Dropping a returned future does not cancel a send that
/// was already queued.
#[derive(Resource, Clone)]
pub struct NakamaSocket(pub Socket);

impl Deref for NakamaSocket {
    type Target = Socket;

    fn deref(&self) -> &Socket {
        &self.0
    }
}

/// The set holding every system the plugin adds, all in `PreUpdate`.
///
/// Order game systems `.after(NakamaSystems)` to see this frame's messages and
/// task results in the same frame.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NakamaSystems;

#[derive(Resource)]
pub(crate) struct SocketEventReceiver(Receiver<RealtimeEvent>);

impl SocketEventReceiver {
    pub(crate) fn new(receiver: Receiver<RealtimeEvent>) -> Self {
        Self(receiver)
    }
}

#[derive(SystemParam)]
pub(crate) struct SocketWriters<'w> {
    connected: MessageWriter<'w, SocketConnected>,
    disconnected: MessageWriter<'w, SocketDisconnected>,
    error: MessageWriter<'w, SocketError>,
    match_data: MessageWriter<'w, MatchDataReceived>,
    match_presence: MessageWriter<'w, MatchPresenceChanged>,
    matchmaker: MessageWriter<'w, MatchmakerMatched>,
    notifications: MessageWriter<'w, NotificationsReceived>,
    status_presence: MessageWriter<'w, StatusPresenceChanged>,
}

impl SocketWriters<'_> {
    fn write(&mut self, event: RealtimeEvent) {
        match event {
            RealtimeEvent::Connected => {
                self.connected.write(SocketConnected);
            }
            RealtimeEvent::Disconnected(i) => {
                self.disconnected.write(SocketDisconnected(i));
            }
            RealtimeEvent::Error(m) => {
                self.error.write(SocketError(m));
            }
            RealtimeEvent::MatchData(m) => {
                self.match_data.write(MatchDataReceived(m));
            }
            RealtimeEvent::MatchPresence(m) => {
                self.match_presence.write(MatchPresenceChanged(m));
            }
            RealtimeEvent::MatchmakerMatched(m) => {
                self.matchmaker.write(MatchmakerMatched(m));
            }
            RealtimeEvent::Notifications(m) => {
                self.notifications.write(NotificationsReceived(m));
            }
            RealtimeEvent::StatusPresence(m) => {
                self.status_presence.write(StatusPresenceChanged(m));
            }
            // A fixed string: an event's `Debug` may carry what must not be logged.
            _ => warn!("realtime: skipping an event the plugin does not forward"),
        }
    }
}

pub(crate) fn forward_socket_events(
    mut receiver: ResMut<SocketEventReceiver>,
    mut writers: SocketWriters,
) {
    loop {
        match receiver.0.try_recv() {
            Ok(event) => writers.write(event),
            Err(TryRecvError::Lagged(skipped)) => {
                warn!("missed {skipped} realtime socket events");
            }
            Err(TryRecvError::Empty | TryRecvError::Closed) => break,
        }
    }
}

/// On resume, probes a live socket with a ping. The result is ignored: a dead
/// connection reaches the game as [`SocketDisconnected`].
///
/// A resume is `WillResume` or `Running` after `WillSuspend` or `Suspended`.
/// bevy_winit 0.20 never sends `WillResume`, only `Running`, and it also sends
/// `Running` at startup, which is no resume. A backend that sends both
/// `WillResume` and `Running` gets one ping.
pub(crate) fn ping_on_resume(
    mut lifecycle: MessageReader<AppLifecycle>,
    mut suspended: Local<bool>,
    socket: Res<NakamaSocket>,
) {
    let mut resumed = false;
    for state in lifecycle.read() {
        match state {
            AppLifecycle::WillSuspend | AppLifecycle::Suspended => *suspended = true,
            AppLifecycle::WillResume | AppLifecycle::Running if *suspended => {
                *suspended = false;
                resumed = true;
            }
            _ => {}
        }
    }
    if resumed && socket.is_connected() {
        let ping = socket.ping();
        IoTaskPool::get()
            .spawn(async move {
                let _ = ping.await;
            })
            .detach();
    }
}
