//! The key manager: generate, import, copy the public key, delete.

mod copy;
mod form_render;
mod forms;
mod import;
pub(crate) mod key_file;
mod keyboard;
mod render;
#[cfg(test)]
mod tests;
mod texts;
mod view;

pub(crate) use import::{default_label, read_small};
pub(crate) use texts::{host_uses_identity, proxy_identity};
pub use view::{KeyManager, KeyManagerEvent};
