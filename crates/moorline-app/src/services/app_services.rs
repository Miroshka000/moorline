use super::{CoreCall, EventHub};
use crate::app_files::AppDirs;
use crate::approvals::ApprovalBroker;
use crate::bridge::BridgeControl;
use gpui::{App, AppContext as _, Entity, Global};
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_ui_panels::SavedPasswords;
use std::future::Future;
use std::sync::Arc;
use tokio::runtime::Handle;

/// What every view of the window works with: the core, the saved passwords (for the keys page
/// alone), the runtime the backends run on, the approval broker, Moorline's folders and the agent
/// bridge. One per app, as a gpui global.
pub struct Services {
    pub core: Core,
    /// `None` where no window shows passwords (tests).
    pub passwords: Option<SavedPasswords>,
    pub approvals: Arc<ApprovalBroker>,
    pub dirs: AppDirs,
    /// The agent bridge server (a rotated token goes there).
    pub bridge: BridgeControl,
    /// Core events, delivered on the UI thread.
    pub events: Entity<EventHub>,
    runtime: Handle,
}

impl Global for Services {}

impl Services {
    /// Makes the services the app global; once, before the first window.
    pub fn install(
        core: Core,
        passwords: Option<SavedPasswords>,
        runtime: Handle,
        approvals: Arc<ApprovalBroker>,
        dirs: AppDirs,
        bridge: BridgeControl,
        cx: &mut App,
    ) {
        let events = cx.new(|cx| EventHub::new(&core, cx));
        cx.set_global(Self {
            core,
            passwords,
            approvals,
            dirs,
            bridge,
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
