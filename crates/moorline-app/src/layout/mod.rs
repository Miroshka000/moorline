//! Tabs and splits as plain data: which panes a tab holds, which one has focus, tab order.
//! Views render this model; keyboard actions change it.

mod pane_grid;
mod tab_list;

pub use pane_grid::*;
pub use tab_list::*;
