use super::{CoreSetup, open_core};
use crate::app_files::{AgentTokenFile, AppDirs, record_app_path};
use crate::approvals::{ApprovalBroker, FeedUpdate};
use crate::bridge::{AgentBridge, HandoverOutcome, agent_bridge};
use crate::interaction::{InteractionBroker, Question};
use crate::prefs::Prefs;
use crate::services::Services;
use crate::shell::AppShell;
use crate::terminal::bind_terminal_keys;
use crate::workspace::bind_workspace_keys;
use gpui::{
    App, AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use gpui_component::Root;
use moorline_api::KError;
use moorline_api::core::Core;
use std::sync::Arc;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

/// The OS identity of the app (AppUserModelID on Windows, bundle id on macOS).
pub const APP_IDENTITY: &str = "org.moorline.app";
/// Size of a new window and the smallest it may get.
const WINDOW_SIZE: (f32, f32) = (1280., 800.);
const MIN_WINDOW_SIZE: (f32, f32) = (720., 480.);

/// The window: records `app_path`, takes the bridge socket over from a headless instance,
/// opens the window on the core and runs until it is closed.
pub fn run_gui(dirs: AppDirs, runtime: Runtime) -> anyhow::Result<()> {
    match record_app_path(&dirs.config_dir) {
        Ok(exe) => tracing::debug!(path = %exe.display(), "app_path recorded"),
        Err(error) => {
            tracing::warn!(%error, "could not record app_path; the bridge cannot start this app")
        }
    }
    let token = AgentTokenFile::new(&dirs.config_dir);
    if let Err(error) = token.ensure() {
        tracing::warn!(%error, "could not prepare the bridge token");
    }
    let (approvals, feed_updates) = ApprovalBroker::new();
    let (interaction, questions) = InteractionBroker::new();
    let setup = CoreSetup {
        dirs: dirs.clone(),
        interaction,
        approver: approvals.clone(),
        headless: false,
    };
    let core = open_core(setup)?;
    serve_bridge(&runtime, agent_bridge(), &core, &token);
    let handle = runtime.handle().clone();
    // The fakes and some backends spawn tasks from the UI thread: they go to this runtime.
    let entered = runtime.enter();
    gpui_platform::application()
        .with_assets(gpui_kit_assets::Assets)
        .run(move |cx| {
            init_ui(cx);
            Services::install(core, handle, approvals, dirs, cx);
            Prefs::install(cx);
            open_main_window(feed_updates, questions, cx);
            cx.activate(true);
        });
    drop(entered);
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    Ok(())
}

/// Components, key bindings and the answer to a click on an approval notification.
pub fn init_ui(cx: &mut App) {
    // Before any window or notification: Windows needs the AppUserModelID for its toasts.
    cx.set_app_identity(APP_IDENTITY, &rust_i18n::t!("app.name"));
    gpui_component::init(cx);
    bind_workspace_keys(cx);
    bind_terminal_keys(cx);
    cx.on_system_notification_response(|_, cx| {
        // The request is answered in the window, never from the notification.
        if let Some(window) = cx.windows().first() {
            let _closed = window.update(cx, |_, window, _| window.activate_window());
        }
    });
}

fn open_main_window(
    feed_updates: mpsc::UnboundedReceiver<FeedUpdate>,
    questions: mpsc::UnboundedReceiver<Question>,
    cx: &mut App,
) {
    let bounds = Bounds::centered(None, size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(rust_i18n::t!("app.name").into_owned().into()),
            ..TitlebarOptions::default()
        }),
        window_min_size: Some(size(px(MIN_WINDOW_SIZE.0), px(MIN_WINDOW_SIZE.1))),
        app_id: Some(APP_IDENTITY.to_owned()),
        ..WindowOptions::default()
    };
    cx.open_window(options, |window, cx| {
        let shell = cx.new(|cx| AppShell::new(feed_updates, questions, window, cx));
        cx.new(|cx| Root::new(shell, window, cx))
    })
    .detach_and_log_err(cx);
}

/// Takes the socket over from a headless instance if one holds it, then serves agents.
fn serve_bridge(
    runtime: &Runtime,
    bridge: Arc<dyn AgentBridge>,
    core: &Core,
    token: &AgentTokenFile,
) {
    let agent = core.agent.clone();
    let token = token.path().to_owned();
    runtime.spawn(async move {
        match bridge.request_handover(token.clone()).await {
            Ok(HandoverOutcome::TakenByGui) => {
                tracing::info!("another window serves agents; this one runs without the bridge");
                return;
            }
            Ok(HandoverOutcome::Accepted { in_flight }) => {
                tracing::info!(in_flight, "a headless instance hands the bridge over");
            }
            Ok(HandoverOutcome::Free) => {}
            Err(KError::Unsupported(why)) => {
                tracing::info!(%why, "agents are not available in this build");
                return;
            }
            Err(error) => tracing::warn!(%error, "handover failed; trying to serve anyway"),
        }
        if let Err(error) = bridge.serve(agent, token, false).await {
            tracing::warn!(%error, "the agent bridge stopped");
        }
    });
}
