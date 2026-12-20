//! The host editor: address, login, jump chain, proxy, agent mode and forwarding, look.

mod form;
mod inputs;
mod jumps;
mod proxy;
mod render;
#[cfg(test)]
mod tests;
mod view;

pub use view::{HostEditor, HostEditorEvent};
