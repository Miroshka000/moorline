//! SFTP: two file panes (this machine or any host each), drag and drop between any two, and the
//! transfer queue.

mod columns;
mod copy_plan;
mod drag;
mod listing;
mod location;
mod pane;
mod pane_edit;
mod pane_fs;
mod pane_hosts;
mod pane_load;
mod pane_ops;
mod pane_render;
mod pane_rows;
mod panel;
mod panel_copy;
mod panel_render;
mod panel_start;
mod queue;
mod queue_model;
mod queue_render;
mod queue_text;
mod selection;
#[cfg(test)]
mod tests;

pub use copy_plan::{CopyItem, CopyTarget, DraggedFiles};
pub use location::Location;
pub use pane::{FilePane, FilePaneEvent};
pub use panel::SftpPanel;
pub use queue::TransferQueue;
