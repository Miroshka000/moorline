use super::open_core;
use crate::app_files::AppDirs;
use crate::approvals::{ApprovalBroker, FeedUpdate};
use crate::bridge::{BridgeControl, serve_gui};
use crate::interaction::{InteractionBroker, Question};
use crate::prefs::Prefs;
use crate::services::Services;
use crate::shell::AppShell;
use crate::theme::AppAssets;
use crate::workspace::bind_workspace_keys;
use gpui::{
    App, AppContext as _, Bounds, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};
use gpui_component::Root;
use moorline_api::core::CoreConfig;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

/// The OS identity of the app (AppUserModelID on Windows, bundle id on macOS).
pub const APP_IDENTITY: &str = "org.moorline.app";
/// Size of a new window and the smallest it may get.
const WINDOW_SIZE: (f32, f32) = (1280., 800.);
const MIN_WINDOW_SIZE: (f32, f32) = (720., 480.);

/// The window: opens the core, starts the agent bridge (taking the socket over from a headless
/// instance), opens the window and runs until it is closed.
pub fn run_gui(dirs: AppDirs, runtime: Runtime) -> anyhow::Result<()> {
    let (approvals, feed_updates) = ApprovalBroker::new();
    let (interaction, questions) = InteractionBroker::new();
    let config = CoreConfig {
        data_dir: dirs.data_dir.clone(),
        config_dir: dirs.config_dir.clone(),
        interaction,
        approver: approvals.clone(),
        headless: false,
    };
    let core = runtime.block_on(open_core(config))?;
    let bridge = BridgeControl::default();
    runtime.spawn(serve_gui(
        core.agent.clone(),
        dirs.config_dir.clone(),
        bridge.clone(),
    ));
    let handle = runtime.handle().clone();
    // Views hand core calls to this runtime; some backends spawn from the UI thread too.
    let entered = runtime.enter();
    let closing = bridge.clone();
    gpui_platform::application()
        .with_assets(AppAssets)
        .run(move |cx| {
            init_ui(cx);
            Services::install(core, handle, approvals, dirs, bridge, cx);
            Prefs::install(cx);
            open_main_window(feed_updates, questions, cx);
            cx.activate(true);
        });
    closing.shutdown();
    drop(entered);
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    Ok(())
}

/// Components, the views' key bindings and the answer to a click on an approval notification.
pub fn init_ui(cx: &mut App) {
    // Before any window or notification: Windows needs the AppUserModelID for its toasts.
    cx.set_app_identity(APP_IDENTITY, &rust_i18n::t!("app.name"));
    gpui_component::init(cx);
    moorline_ui_term::init(cx);
    moorline_ui_panels::init(cx);
    bind_workspace_keys(cx);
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
