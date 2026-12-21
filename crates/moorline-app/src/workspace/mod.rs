//! The main window after unlock: the left column, tabs and splits, the right panel, the approval
//! feed, the status line, the palette and every workspace shortcut.

mod action_bindings;
mod actions;
mod context_commands;
mod key_table;
mod mode_button;
mod page_commands;
mod pane_commands;
mod pane_events;
mod status_line;
mod tab_strip;
mod workspace_commands;
mod workspace_render;
mod workspace_tab;
mod workspace_view;

pub use actions::*;
pub use key_table::*;
pub use mode_button::*;
pub use status_line::*;
pub use tab_strip::*;
pub use workspace_tab::*;
pub use workspace_view::*;
