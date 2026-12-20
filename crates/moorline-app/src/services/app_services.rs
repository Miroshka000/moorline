use super::{CoreCall, EventHub};
use crate::app_files::{AgentTokenFile, AppDirs};
use crate::approvals::ApprovalBroker;
use gpui::{App, AppContext as _, Entity, Global};
use moorline_api::KResult;
use moorline_api::core::Core;
use std::future::Future;
use std::sync::Arc;
use tokio::runtime::Handle;

/// What every view of the window works with: the core, the runtime its backends run on, the
/// approval broker and Moorline's files. One per app, as a gpui global.
pub struct Services {
    pub core: Core,
    pub approvals: Arc<ApprovalBroker>,
    pub dirs: AppDirs,
    pub token: AgentTokenFile,
    /// Core events, delivered on the UI thread.
    pub events: Entity<EventHub>,
    runtime: Handle,
}

impl Global for Services {}

impl Services {
    /// Makes the services the app global; once, before the first window.
    pub fn install(
        core: Core,
        runtime: Handle,
        approvals: Arc<ApprovalBroker>,
        dirs: AppDirs,
        cx: &mut App,
    ) {
        let events = cx.new(|cx| EventHub::new(&core, cx));
        let token = AgentTokenFile::new(&dirs.config_dir);
        cx.set_global(Self {
            core,
            approvals,
            dirs,
            token,
            events,
            runtime,
        });
    }

    /// The services of this app.
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// A clone of the core, for moving into backend work.
    pub fn core(cx: &App) -> Core {
        Self::global(cx).core.clone()
    }

    /// Runs `work` on the backends' runtime; await the result on the UI thread.
    pub fn call<T, F>(cx: &App, work: F) -> CoreCall<T>
    where
        T: Send + 'static,
        F: Future<Output = KResult<T>> + Send + 'static,
    {
        CoreCall::new(Self::global(cx).runtime.spawn(work))
    }

    /// Runs `work` on the backends' runtime without waiting for it.
    pub fn spawn<F>(cx: &App, work: F)
    where
        F: Future<Output = ()> + Send + 'static,
    {
        drop(Self::global(cx).runtime.spawn(work));
    }
}
