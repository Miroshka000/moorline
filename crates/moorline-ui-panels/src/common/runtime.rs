//! Bridge from gpui views to the tokio runtime the core runs on.

use gpui::{AsyncApp, AsyncWindowContext, Context, WeakEntity, Window};
use moorline_api::{KError, KResult};
use std::future::Future;
use tokio::runtime::Handle;

/// The tokio runtime the app entered on the UI thread (`Runtime::enter`) before creating views.
/// Core futures run there: gpui's executor has no tokio reactor, and the real backends (russh,
/// timers, sockets) need one. Cheap to clone.
#[derive(Clone)]
pub struct CoreRuntime(Option<Handle>);

impl CoreRuntime {
    /// The runtime entered on this thread. Without one every call fails with `KError::Internal`,
    /// which the panels show instead of panicking.
    pub fn current() -> Self {
        Self(Handle::try_current().ok())
    }

    /// Starts `work` on tokio; the returned future resolves on any executor.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = KResult<T>> + Send + 'static,
    ) -> impl Future<Output = KResult<T>> + 'static {
        let join = self.0.as_ref().map(|handle| handle.spawn(work));
        async move {
            let Some(join) = join else {
                return Err(KError::Internal(
                    "no tokio runtime was entered on the UI thread".into(),
                ));
            };
            join.await.unwrap_or_else(|error| {
                Err(KError::Internal(format!("background task failed: {error}")))
            })
        }
    }

    /// Runs blocking `work` (file system, parsing files) on tokio's blocking pool.
    pub fn spawn_blocking<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> KResult<T> + Send + 'static,
    ) -> impl Future<Output = KResult<T>> + 'static {
        self.spawn(async move {
            tokio::task::spawn_blocking(work)
                .await
                .unwrap_or_else(|error| {
                    Err(KError::Internal(format!("blocking task failed: {error}")))
                })
        })
    }

    /// Runs `work` on tokio, then `done` with its result on the UI thread while the view lives.
    pub fn run<V: 'static, T: Send + 'static>(
        &self,
        cx: &mut Context<V>,
        work: impl Future<Output = KResult<T>> + Send + 'static,
        done: impl FnOnce(&mut V, KResult<T>, &mut Context<V>) + 'static,
    ) {
        let pending = self.spawn(work);
        cx.spawn(async move |view: WeakEntity<V>, cx: &mut AsyncApp| {
            let result = pending.await;
            // A view closed in the meantime has nobody left to tell.
            let _view_closed = view.update(cx, |view, cx| done(view, result, cx));
        })
        .detach();
    }

    /// Like [`Self::run`], for answers that need the window (e.g. filling inputs).
    pub fn run_in<V: 'static, T: Send + 'static>(
        &self,
        window: &Window,
        cx: &mut Context<V>,
        work: impl Future<Output = KResult<T>> + Send + 'static,
        done: impl FnOnce(&mut V, KResult<T>, &mut Window, &mut Context<V>) + 'static,
    ) {
        let pending = self.spawn(work);
        cx.spawn_in(
            window,
            async move |view: WeakEntity<V>, cx: &mut AsyncWindowContext| {
                let result = pending.await;
                // A view closed in the meantime has nobody left to tell.
                let _view_closed =
                    view.update_in(cx, |view, window, cx| done(view, result, window, cx));
            },
        )
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_runtime_calls_fail_instead_of_panicking() {
        let runtime = CoreRuntime(None);
        let result = futures_lite_block_on(runtime.spawn(async { Ok(1) }));
        assert!(matches!(result, Err(KError::Internal(_))));
    }

    #[test]
    fn work_runs_on_the_entered_runtime() {
        let tokio = tokio::runtime::Runtime::new().unwrap();
        let _entered = tokio.enter();
        let runtime = CoreRuntime::current();
        let pending = runtime.spawn(async {
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            Ok(7)
        });
        assert_eq!(tokio.block_on(pending).unwrap(), 7);
        let blocking = runtime.spawn_blocking(|| Ok("disk"));
        assert_eq!(tokio.block_on(blocking).unwrap(), "disk");
    }

    /// Polls a future that never waits on I/O to completion on this thread.
    fn futures_lite_block_on<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }
}
