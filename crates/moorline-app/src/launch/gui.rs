use super::first_bounds::first_bounds;
use super::open_window_core;
use crate::app_files::AppDirs;
use crate::approvals::{ApprovalBroker, FeedUpdate};
use crate::bridge::{BridgeControl, serve_gui};
use crate::interaction::{InteractionBroker, Question};
use crate::prefs::Prefs;
use crate::services::Services;
use crate::shell::AppShell;
use crate::theme::{AppAssets, install_palette};
use crate::workspace::bind_workspace_keys;
use gpui::{
    App, AppContext as _, TaskExt as _, TitlebarOptions, WindowBounds, WindowOptions, point, px,
    size,
};
use gpui_component::Root;
use moorline_api::core::CoreConfig;
use moorline_core::WindowCore;
use moorline_ui_panels::SavedPasswords;
use tokio::runtime::Runtime;
use tokio::sync::mpsc;

/// The OS identity of the app (AppUserModelID on Windows, bundle id on macOS).
pub const APP_IDENTITY: &str = "org.moorline.app";
/// The smallest a window may get.
const MIN_WINDOW_SIZE: (f32, f32) = (720., 480.);
/// Where macOS puts the first of its window buttons in our strip.
const TRAFFIC_LIGHT: f32 = 12.;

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
    let WindowCore { core, secrets } = runtime.block_on(open_window_core(config))?;
    let passwords = Some(SavedPasswords::new(secrets));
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
            Services::install(core, passwords, handle, approvals, dirs, bridge, cx);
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
    install_palette(cx);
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
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(first_bounds(cx))),
        // The app draws the top of the window itself; the title is for the taskbar.
        titlebar: Some(TitlebarOptions {
            title: Some(rust_i18n::t!("app.name").into_owned().into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(TRAFFIC_LIGHT), px(TRAFFIC_LIGHT))),
        }),
        app_owns_titlebar_drag: true,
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
