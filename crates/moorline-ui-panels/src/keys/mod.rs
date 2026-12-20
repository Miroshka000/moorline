//! The key manager: generate, import, copy the public key, delete.

mod import;
pub(crate) mod key_file;
mod render;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use import::default_label;
pub use view::{KeyManager, KeyManagerEvent};
