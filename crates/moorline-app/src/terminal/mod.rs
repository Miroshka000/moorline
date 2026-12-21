//! Terminal panes: a shell (SSH or local) feeding a terminal model, and a stand-in view of the
//! model until the `moorline-ui-term` view (P8) is wired in round 2.

mod key_input;
mod line_runs;
mod shell_link;
mod terminal_pane;

pub use key_input::*;
pub use line_runs::*;
pub use shell_link::*;
pub use terminal_pane::*;
