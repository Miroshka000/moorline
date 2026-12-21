//! Snippets with `{{variables}}`: pick, fill in, paste into the terminal; edit and pin per host.

mod actions;
mod command_text;
mod detail_render;
mod editor;
mod editor_render;
mod keyboard;
mod render;
mod search;
pub(crate) mod template;
#[cfg(test)]
mod tests;
mod view;

pub use view::{SnippetsEvent, SnippetsPanel};
