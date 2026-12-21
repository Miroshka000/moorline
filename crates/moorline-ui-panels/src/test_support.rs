//! Helpers for the view tests: the fake core's tokio runtime, opening a view in a test window
//! and waiting for the core's answers.

use gpui::{AppContext as _, Context, Entity, Render, TestAppContext, VisualTestContext, Window};
use gpui_component::Root;
use gpui_component::input::{InputState, TextareaState};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Duration;

static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

/// Polls of [`wait_until`] before it gives up (5 ms apart).
const WAIT_POLLS: usize = 1000;

/// Enters the shared tokio runtime on this thread, like the app does before creating views.
pub fn enter_tokio() -> tokio::runtime::EnterGuard<'static> {
    RUNTIME
        .get_or_init(|| tokio::runtime::Runtime::new().expect("tokio runtime for view tests"))
        .enter()
}

/// gpui-component and the panels' key bindings. The fake core answers from tokio threads, so
/// the test scheduler has to accept wake-ups from outside its own thread (`allow_parking`).
pub fn init(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::init(cx);
        // The clock of a test stands still: what glides would never arrive.
        cx.set_reduce_motion(true);
    });
}

/// Opens `build` inside a `Root` (dropdowns and notifications need one) in a new test window.
pub fn open<V: Render + 'static>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
) -> (Entity<V>, &mut VisualTestContext) {
    let slot: Rc<RefCell<Option<Entity<V>>>> = Rc::default();
    let filled = slot.clone();
    let (_, window) = cx.add_window_view(move |window, cx| {
        let view = cx.new(|cx| build(window, cx));
        *filled.borrow_mut() = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = slot.borrow_mut().take().expect("the window built the view");
    (view, window)
}

/// Runs gpui until `done` holds, giving the fake core's tokio tasks time to answer.
pub fn wait_until(
    cx: &mut VisualTestContext,
    what: &str,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    for _ in 0..WAIT_POLLS {
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("timed out waiting for {what}");
}

/// Draws the window in the light and the dark theme: every element of the current state is
/// laid out and painted once in each.
pub fn draw_both_themes(cx: &mut VisualTestContext) {
    for mode in [
        gpui_component::ThemeMode::Light,
        gpui_component::ThemeMode::Dark,
    ] {
        cx.update(|window, cx| gpui_component::Theme::change(mode, Some(window), cx));
        draw(cx);
    }
}

/// Draws a frame so element bounds (`debug_bounds`) are current.
pub fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

/// `key` with the platform's command modifier: `ctrl-a` here, `cmd-a` on macOS.
pub fn primary(key: &str) -> String {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    format!("{modifier}-{key}")
}

/// Clicks the middle of the element drawn with `selector` (drawn first, so it is current).
pub fn click(cx: &mut VisualTestContext, selector: &str) {
    draw(cx);
    // `debug_bounds` takes `&'static str`; a test leaks a few short selectors.
    let selector: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    let at = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not on screen"))
        .center();
    cx.simulate_click(at, gpui::Modifiers::none());
}

/// Types `text` into an input, replacing what was there.
pub fn set_text(cx: &mut VisualTestContext, input: &Entity<InputState>, text: &str) {
    let text = text.to_owned();
    input.update_in(cx, |input, window, cx| input.set_value(text, window, cx));
}

/// Like [`set_text`], for a multi-line field.
pub fn set_area(cx: &mut VisualTestContext, area: &Entity<TextareaState>, text: &str) {
    let text = text.to_owned();
    area.update_in(cx, |area, window, cx| area.set_value(text, window, cx));
}

/// Runs `future` on the shared runtime and waits for it (from a helper thread, so the test
/// thread's entered runtime context is never blocked on).
pub fn on_tokio<T: Send + 'static>(
    future: impl std::future::Future<Output = T> + Send + 'static,
) -> T {
    let runtime = RUNTIME
        .get_or_init(|| tokio::runtime::Runtime::new().expect("tokio runtime for view tests"))
        .handle()
        .clone();
    std::thread::spawn(move || runtime.block_on(future))
        .join()
        .expect("the helper thread finished")
}
