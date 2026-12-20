//! A terminal view in a gpui test window, and waiting for what it shows.

pub mod ssh_shells;

use gpui::{Entity, Focusable, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_ui_term::{TerminalSource, TerminalView};
use std::time::{Duration, Instant};

pub fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// Opens `source` in a focused, active test window.
pub fn open(
    cx: &mut TestAppContext,
    core: Core,
    source: TerminalSource,
) -> (Entity<TerminalView>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        moorline_ui_term::init(cx);
    });
    let (view, cx) = cx.add_window_view(|window, cx| TerminalView::new(core, source, window, cx));
    let handle = view.clone();
    cx.update(|window, cx| {
        window.activate_window();
        window.focus(&handle.focus_handle(cx), cx);
    });
    (view, cx)
}

/// Lets timers, tasks and the tokio side move on, then draws a frame.
pub fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub fn wait_for(
    cx: &mut VisualTestContext,
    what: &str,
    timeout: Duration,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + timeout;
    loop {
        settle(cx);
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

pub fn screen(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |view, _| view.screen_text())
}

/// Types `line` and presses Enter.
pub fn run(cx: &mut VisualTestContext, line: &str) {
    cx.simulate_input(line);
    cx.simulate_keystrokes("enter");
}
