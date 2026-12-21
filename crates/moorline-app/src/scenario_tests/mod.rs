//! The app's window in a headless gpui test platform on `FakeCore`: keys are pressed and buttons
//! are clicked where they are drawn, text is typed into focused fields, as a person would.
//!
//! - [`round_one`]: the scenario of PLAN.md (P9).
//! - [`feed_guards`]: the approval feed never answers a request the user did not read.
//! - [`left_column`]: pages, folding, the host menu, the right panel and the keyboard rule.
//! - [`questions`]: host keys, passwords and forwarded-agent signatures.
//! - [`window_life`]: OS notifications, timeouts, locking, appearance.
//! - [`real_servers`]: the I2 scenario on the real backends and the testenv servers, and
//!   [`real_terminal`]: terminal throughput on them (both ignored without testenv).

mod bridge_chain;
mod bridge_live;
mod feed_guards;
mod left_column;
mod many_tabs;
mod questions;
mod real_app;
mod real_servers;
mod real_shell_keys;
mod real_terminal;
mod round_one;
mod window_life;

use crate::app_files::AppDirs;
use crate::approvals::{ARMING_DELAY, ApprovalBroker, ApprovalFeed};
use crate::bridge::BridgeControl;
use crate::interaction::InteractionBroker;
use crate::launch::init_ui;
use crate::prefs::Prefs;
use crate::services::Services;
use crate::shell::AppShell;
use crate::workspace::{SHORTCUTS, Workspace, keys_here};
use gpui::{
    Action, AppContext as _, Bounds, Entity, Modifiers, Pixels, Point, TestAppContext,
    VisualTestContext,
};
use gpui_component::Root;
use moorline_api::KResult;
use moorline_api::agent::{AgentMode, CallContext, ExecReq, ExecResult};
use moorline_api::ids::HostId;
use moorline_testkit::{FakeCore, VaultStart};
use moorline_ui_panels::SavedPasswords;
use moorline_ui_term::ShellState;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::task::JoinHandle;

/// How long a step may take before the test gives up.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// Simulated time between two frames.
const FRAME_TIME: Duration = Duration::from_millis(50);

/// One window at a time: the UI language (`rust_i18n`) is global to the process, every window
/// sets it when it opens and a test changes it, so windows of parallel tests would redraw each
/// other's texts between a test's frames.
static ONE_WINDOW_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The app's window on a fake core, with what tests reach into.
struct TestApp {
    fake: FakeCore,
    runtime: tokio::runtime::Runtime,
    shell: Entity<AppShell>,
    interaction: Arc<InteractionBroker>,
    _dirs: tempfile::TempDir,
    // Last field: released after the backend runtime has shut down.
    _one_window: MutexGuard<'static, ()>,
}

/// Opens the window on a fake core whose vault starts as `start`.
fn open_app(cx: &mut TestAppContext, start: VaultStart) -> (TestApp, &mut VisualTestContext) {
    // A test that failed while holding the lock leaves nothing behind that matters here.
    let one_window = ONE_WINDOW_AT_A_TIME
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("a test runtime");
    let dirs = tempfile::tempdir().expect("a scratch folder");
    let (approvals, feed_updates) = ApprovalBroker::new();
    let (interaction, questions) = InteractionBroker::new();
    let fake = FakeCore::builder()
        .vault(start)
        .approver(approvals.clone())
        .interaction(interaction.clone())
        .build();
    let app_dirs = AppDirs {
        config_dir: dirs.path().join("config"),
        data_dir: dirs.path().join("data"),
        ssh_dir: None,
    };
    cx.executor().allow_parking();
    let (core, handle) = (fake.core.clone(), runtime.handle().clone());
    let passwords = SavedPasswords::new(fake.identities.clone());
    cx.update(|cx| {
        init_ui(cx);
        cx.set_reduce_motion(true);
        Services::install(
            core,
            Some(passwords),
            handle,
            approvals,
            app_dirs,
            BridgeControl::default(),
            cx,
        );
        Prefs::install(cx);
    });
    let mut shell = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppShell::new(feed_updates, questions, window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app = TestApp {
        fake,
        runtime,
        shell: shell.expect("the window built its shell"),
        interaction,
        _dirs: dirs,
        _one_window: one_window,
    };
    (app, window)
}

impl TestApp {
    fn feed(&self, cx: &mut VisualTestContext) -> Entity<ApprovalFeed> {
        cx.read(|cx| self.shell.read(cx).feed().clone())
    }

    fn workspace(&self, cx: &mut VisualTestContext) -> Option<Entity<Workspace>> {
        cx.read(|cx| self.shell.read(cx).workspace().cloned())
    }

    /// An agent's `exec` on `host`, running on the backend runtime until someone answers.
    fn ask(&self, host: &str, command: &str, sudo: bool) -> JoinHandle<KResult<ExecResult>> {
        let agent = self.fake.core.agent.clone();
        let request = ExecReq {
            sudo,
            ..exec(host, command)
        };
        self.runtime
            .spawn(async move { agent.exec(&claude(), request).await })
    }
}

fn exec(host: &str, command: &str) -> ExecReq {
    ExecReq {
        host: host.to_owned(),
        command: command.to_owned(),
        cwd: None,
        timeout_secs: 30,
        background_after_secs: 30,
        sudo: false,
        stdin: None,
    }
}

fn claude() -> CallContext {
    CallContext {
        client: "claude-code".to_owned(),
    }
}

/// Lets gpui tasks and the backend runtime run, drawing frames as the real window does, until
/// `done` holds.
fn settle(
    cx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < STEP_TIMEOUT {
        cx.run_until_parked();
        frame(cx);
        if done(cx) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// One frame, after some time has passed: layout, paint, focus and dialog transitions settle
/// like on screen.
fn frame(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(FRAME_TIME);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
}

/// Frames for a person's reading time, longer than the approval feed's arming delay.
fn read_for_a_moment(cx: &mut VisualTestContext) {
    let frames = ARMING_DELAY.as_millis() / FRAME_TIME.as_millis() + 1;
    for _ in 0..frames {
        frame(cx);
    }
}

/// Where the element drawn with `selector` (see `debug_selector`) is, after a frame.
fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
    frame(cx);
    cx.debug_bounds(selector)
}

/// Clicks the element drawn with `selector` as soon as it is drawn: what the window shows comes
/// from the backend runtime in its own time, as for a person waiting for the list to appear.
/// `false` if it is never drawn.
fn click(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    let mut drawn = None;
    settle(cx, |cx| {
        drawn = cx.debug_bounds(selector);
        drawn.is_some()
    });
    let Some(bounds) = drawn else {
        return false;
    };
    click_at(cx, bounds.center());
    true
}

/// Clicks `selector` after reading for a moment (approval buttons wait for that).
fn click_after_reading(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    read_for_a_moment(cx);
    click(cx, selector)
}

/// A click at a spot on the screen, whatever is drawn there now.
fn click_at(cx: &mut VisualTestContext, point: Point<Pixels>) {
    cx.simulate_click(point, Modifiers::none());
    frame(cx);
}

fn pending(feed: &Entity<ApprovalFeed>, cx: &mut VisualTestContext) -> usize {
    cx.read(|cx| feed.read(cx).pending_count())
}

fn host_mode(
    workspace: &Entity<Workspace>,
    host: HostId,
    cx: &mut VisualTestContext,
) -> Option<AgentMode> {
    cx.read(|cx| {
        let directory = workspace.read(cx).directory().read(cx);
        directory.host(host).map(|h| h.agent_mode)
    })
}

/// The keys of the app command `A` on this OS, as a person types them (ARCHITECTURE §7).
fn keys_of<A: Action>() -> &'static str {
    SHORTCUTS
        .iter()
        .find(|shortcut| (shortcut.action)().name() == A::name_for_type())
        .map(keys_here)
        .unwrap_or_else(|| panic!("{} has no shortcut", A::name_for_type()))
}

fn active_pane_state(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Option<ShellState> {
    cx.read(|cx| {
        let workspace = workspace.read(cx);
        let tab = workspace.tabs().active()?;
        let pane = tab.focused()?.terminal()?;
        Some(pane.read(cx).state().clone())
    })
}

/// A fresh install creates its vault through the window: `password` typed twice, then
/// "Create"; returns once the workspace shows.
fn create_vault(shell: &Entity<AppShell>, password: &str, cx: &mut VisualTestContext) {
    let unlock = cx
        .read(|cx| shell.read(cx).unlock_view().cloned())
        .expect("a new install starts on the create-vault screen");
    assert!(cx.read(|cx| unlock.read(cx).is_creating()));
    assert!(click(cx, "unlock-password"), "the password field is drawn");
    cx.simulate_input(password);
    assert!(click(cx, "unlock-repeat"), "the repeat field is drawn");
    cx.simulate_input(password);
    assert!(click(cx, "unlock-submit"), "the create button is drawn");
    let opened = |cx: &mut VisualTestContext| cx.read(|cx| shell.read(cx).workspace().is_some());
    assert!(settle(cx, opened), "the vault opens");
}

fn has_dialog(cx: &mut VisualTestContext) -> bool {
    use gpui_component::WindowExt as _;
    cx.update(|window, cx| window.has_active_dialog(cx))
}
