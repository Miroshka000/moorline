//! Terminal fakes: models, TUI button profiles and local shells.

mod local_shell;
mod terminal;
mod tui;

pub use local_shell::*;
pub use terminal::{DEMO_LINK, FakeTerminal};
pub use tui::*;

use moorline_api::term::{TermSize, TerminalFactory, TerminalModel};

/// [`TerminalFactory`] of [`FakeTerminal`]s: on the demo screen (default) or blank.
#[derive(Debug, Clone, Copy)]
pub struct FakeTerminalFactory {
    demo: bool,
}

impl FakeTerminalFactory {
    /// Terminals start on the demo screen: colours, a link, an image.
    pub fn demo() -> Self {
        Self { demo: true }
    }

    /// Terminals start empty.
    pub fn blank() -> Self {
        Self { demo: false }
    }
}

impl Default for FakeTerminalFactory {
    fn default() -> Self {
        Self::demo()
    }
}

impl TerminalFactory for FakeTerminalFactory {
    fn create(&self, size: TermSize, scrollback_lines: usize) -> Box<dyn TerminalModel> {
        if self.demo {
            Box::new(FakeTerminal::demo(size, scrollback_lines))
        } else {
            Box::new(FakeTerminal::blank(size, scrollback_lines))
        }
    }
}
