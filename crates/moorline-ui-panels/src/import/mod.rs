//! The `~/.ssh/config` import wizard with a preview.

mod plan;
mod render;
#[cfg(test)]
mod tests;
mod view;

pub use view::{ImportEvent, ImportWizard};
