//! The `~/.ssh/config` import wizard with a preview.

mod host_row;
mod plan;
mod render;
mod save;
#[cfg(test)]
mod tests;
mod view;

pub use view::{ImportEvent, ImportWizard};
