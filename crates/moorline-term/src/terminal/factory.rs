use super::WeztermTerminal;
use moorline_api::term::{TermSize, TerminalFactory, TerminalModel};

/// [`TerminalFactory`] of [`WeztermTerminal`]s.
#[derive(Debug, Default, Clone, Copy)]
pub struct WeztermTerminals;

impl WeztermTerminals {
    /// The factory; it holds no state, every terminal is independent.
    pub fn new() -> Self {
        Self
    }
}

impl TerminalFactory for WeztermTerminals {
    fn create(&self, size: TermSize, scrollback_lines: usize) -> Box<dyn TerminalModel> {
        Box::new(WeztermTerminal::new(size, scrollback_lines))
    }
}
