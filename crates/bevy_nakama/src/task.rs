//! Bridges client futures to entity events without blocking the frame.

use bevy::prelude::*;
use bevy::tasks::futures::check_ready;
use bevy::tasks::{IoTaskPool, Task};

type Finish = Box<dyn FnOnce(&mut Commands, Entity) + Send>;

/// Triggered on the task entity when a Nakama request finishes.
///
/// Attach a handler with `.observe(|done: On<NakamaTaskDone<T>>| ..)`. The
/// entity is despawned right after the observers run.
#[derive(EntityEvent)]
pub struct NakamaTaskDone<T: Send + Sync + 'static> {
    /// The task entity.
    pub entity: Entity,
    /// The outcome of the request.
    pub result: Result<T, nakama_client::Error>,
}

#[derive(Component)]
pub(crate) struct NakamaTask(Task<Finish>);

/// Spawns Nakama requests as Bevy tasks.
pub trait NakamaCommandsExt {
    /// Polls `future` on the IO task pool and triggers [`NakamaTaskDone`] on
    /// the returned entity when it completes.
    fn spawn_nakama_task<T, F>(&mut self, future: F) -> EntityCommands<'_>
    where
        T: Send + Sync + 'static,
        F: Future<Output = Result<T, nakama_client::Error>> + Send + 'static;
}

impl NakamaCommandsExt for Commands<'_, '_> {
    fn spawn_nakama_task<T, F>(&mut self, future: F) -> EntityCommands<'_>
    where
        T: Send + Sync + 'static,
        F: Future<Output = Result<T, nakama_client::Error>> + Send + 'static,
    {
        let task = IoTaskPool::get().spawn(async move {
            let result = future.await;
            let finish: Finish = Box::new(move |commands, entity| {
                commands.trigger(NakamaTaskDone { entity, result });
            });
            finish
        });
        self.spawn(NakamaTask(task))
    }
}

pub(crate) fn poll_nakama_tasks(
    mut commands: Commands,
    mut tasks: Query<(Entity, &mut NakamaTask)>,
) {
    for (entity, mut task) in &mut tasks {
        if let Some(finish) = check_ready(&mut task.0) {
            finish(&mut commands, entity);
            commands.entity(entity).despawn();
        }
    }
}
