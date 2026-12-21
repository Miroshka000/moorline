//! A terminal view in a gpui test window, and waiting for what it shows. Shared by the view's
//! own tests (`src/view/tests.rs`) and the integration tests; the including module brings
//! `init`, `TerminalSource` and `TerminalView` into scope.

use super::{TerminalSource, TerminalView, init};
use gpui::{Entity, Focusable, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use std::time::{Duration, Instant};

/// A tokio runtime for the backends; enter it before opening a view.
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
        init(cx);
        // The clock of a test stands still: a cursor on its way would never arrive.
        cx.set_reduce_motion(true);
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

/// Settles until `done` holds; fails after `timeout` of real time.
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
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The visible rows of the terminal.
pub fn screen(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |view, _| view.screen_text())
}
