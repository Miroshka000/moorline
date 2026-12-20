//! The main window after unlock: host column, tabs and splits, the right panel, the approval
//! feed, the status line, the palette and every workspace shortcut.

mod actions;
mod status_line;
mod tab_strip;
mod workspace_commands;
mod workspace_tab;
mod workspace_view;

pub use actions::*;
pub use status_line::*;
pub use tab_strip::*;
pub use workspace_tab::*;
pub use workspace_view::*;
