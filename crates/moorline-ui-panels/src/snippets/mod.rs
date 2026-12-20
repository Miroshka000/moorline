//! Snippets with `{{variables}}`: pick, fill in, paste into the terminal; edit and pin per host.

mod actions;
mod editor;
mod render;
pub(crate) mod template;
#[cfg(test)]
mod tests;
mod view;

pub use view::{SnippetsEvent, SnippetsPanel};
