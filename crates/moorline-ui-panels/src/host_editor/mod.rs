//! The host editor: address, login, jump chain, proxy, agent mode and forwarding, look.

mod form;
mod inputs;
mod jumps;
mod problems;
mod proxy;
mod render;
mod render_sections;
mod save;
#[cfg(test)]
mod tests;
mod view;

pub use view::{HostEditor, HostEditorEvent};
