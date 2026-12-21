//! The host editor: address, login, jump chain, proxy, agent mode and forwarding, look.

mod choices;
mod form;
mod inputs;
mod jumps;
mod parse;
mod problems;
mod proxy;
mod render;
mod render_agent;
mod render_delete;
mod render_route;
mod render_sections;
mod replaced_identity;
mod save;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_passwords;
mod view;

pub use view::{HostEditor, HostEditorEvent};
