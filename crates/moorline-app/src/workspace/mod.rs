//! The main window after unlock: the connect plate and the tabs on top, the left column, splits
//! under the bar of their host, the right panel, the approval feed, the status line, the palette
//! and every workspace shortcut.

mod action_bindings;
mod actions;
mod all_tabs;
mod center_render;
mod closing_tab;
mod connect_plate;
mod context_commands;
mod host_bar;
mod key_table;
mod mode_button;
mod page_commands;
mod palette_render;
mod pane_commands;
mod pane_events;
mod panes_render;
mod password_events;
mod start_page;
mod status_line;
mod tab_motion;
mod tab_row;
mod tab_strip;
mod tab_widths;
mod title_strip;
mod workspace_commands;
mod workspace_render;
mod workspace_tab;
mod workspace_view;

pub use actions::*;
pub use closing_tab::*;
pub use connect_plate::keys_text;
pub use key_table::*;
pub use mode_button::*;
pub use status_line::*;
pub use tab_motion::*;
pub use tab_row::*;
pub use tab_strip::*;
pub use workspace_tab::*;
pub use workspace_view::*;
