//! The key manager: generate, import, copy the public key, delete.

mod forms;
mod import;
pub(crate) mod key_file;
mod render;
#[cfg(test)]
mod tests;
mod texts;
mod view;

pub(crate) use import::{default_label, read_small};
pub use view::{KeyManager, KeyManagerEvent};
