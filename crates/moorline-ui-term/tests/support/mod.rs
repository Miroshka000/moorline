//! Helpers of the integration tests: the shared test window (`window.rs`) and typing commands.

mod window;

use gpui::VisualTestContext;
use moorline_ui_term::{TerminalSource, TerminalView, init};
pub use window::*;

/// Types `line` and presses Enter.
pub fn run(cx: &mut VisualTestContext, line: &str) {
    cx.simulate_input(line);
    cx.simulate_keystrokes("enter");
}
