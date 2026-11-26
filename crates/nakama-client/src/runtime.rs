//! The tokio runtime the client's requests run on: the caller's, or one the
//! client owns.

use crate::Error;
use std::future::Future;
use std::sync::Arc;
use tokio::runtime::{Builder, Handle, RuntimeFlavor};

/// Where the client spawns its work. Cheap to clone.
#[derive(Clone)]
pub(crate) struct Runtime {
    handle: Handle,
    /// Keeps an owned runtime alive while any clone exists; `None` when borrowed.
    _owned: Option<Arc<OwnedRuntime>>,
}

/// An owned runtime that shuts down without blocking when dropped, so the
/// last drop never panics, even inside an async context or a worker thread.
struct OwnedRuntime(Option<tokio::runtime::Runtime>);

impl Drop for OwnedRuntime {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

impl Runtime {
    /// Borrows the current tokio runtime if it is multi-thread; otherwise
    /// starts a one-worker runtime whose thread is named `nakama-client`.
    ///
    /// A current-thread runtime is never borrowed: it only runs tasks while
    /// its own thread is inside `block_on`, so requests driven from another
    /// executor would never make progress.
    ///
    /// # Panics
    ///
    /// Panics if the OS cannot start the runtime's worker thread.
    pub(crate) fn new() -> Runtime {
        if let Ok(handle) = Handle::try_current()
            && handle.runtime_flavor() == RuntimeFlavor::MultiThread
        {
            return Runtime {
                handle,
                _owned: None,
            };
        }
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("nakama-client")
            .enable_all()
            .build()
            .expect("failed to start nakama-client tokio runtime");
        Runtime {
            handle: runtime.handle().clone(),
            _owned: Some(Arc::new(OwnedRuntime(Some(runtime)))),
        }
    }

    /// Spawns `future` now; the returned future resolves to its output, or to
    /// [`Error::Internal`] if the task panicked or the runtime shut down.
    pub(crate) fn spawn<F>(
        &self,
        future: F,
    ) -> impl Future<Output = Result<F::Output, Error>> + Send + use<F>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        let task = self.handle.spawn(future);
        async move {
            task.await
                .map_err(|e| Error::Internal(format!("client task failed: {e}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn borrows_the_current_runtime() {
        let runtime = Runtime::new();
        assert!(runtime._owned.is_none());
        assert_eq!(runtime.spawn(async { 7 }).await, Ok(7));
    }

    #[test]
    fn owns_a_runtime_inside_current_thread_runtime() {
        let ambient = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let runtime = ambient.block_on(async { Runtime::new() });
        assert!(runtime._owned.is_some());
    }

    #[test]
    fn borrowed_runtime_shutdown_gives_internal_error() {
        let ambient = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .build()
            .unwrap();
        let runtime = ambient.block_on(async { Runtime::new() });
        assert!(runtime._owned.is_none());
        drop(ambient);
        let result = futures::executor::block_on(runtime.spawn(async { 7 }));
        assert!(matches!(result, Err(Error::Internal(_))), "got {result:?}");
    }

    #[test]
    fn owns_a_runtime_outside_tokio() {
        let runtime = Runtime::new();
        assert!(runtime._owned.is_some());
        let thread_name = runtime.spawn(async { std::thread::current().name().map(str::to_owned) });
        let thread_name = futures::executor::block_on(thread_name);
        assert_eq!(thread_name, Ok(Some("nakama-client".to_owned())));
    }

    #[test]
    fn dropping_inside_an_async_context_does_not_panic() {
        let runtime = Runtime::new();
        let other = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        other.block_on(async move { drop(runtime) });
    }

    #[test]
    fn shutdown_cancels_pending_tasks() {
        let runtime = Runtime::new();
        let task = runtime.spawn(std::future::pending::<()>());
        drop(runtime);
        let result = futures::executor::block_on(task);
        assert!(matches!(result, Err(Error::Internal(_))), "got {result:?}");
    }
}
