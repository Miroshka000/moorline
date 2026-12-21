//! The key manager: generate, import, take over what lies in `~/.ssh`, copy the public key, show
//! and copy a saved password, delete.

mod copy;
mod form_render;
mod forms;
mod found;
mod found_render;
mod import;
pub(crate) mod key_file;
mod keyboard;
mod render;
mod render_row;
mod reveal;
mod saved_passwords;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_reveal;
mod texts;
mod view;

pub(crate) use import::{default_label, read_small};
pub use saved_passwords::SavedPasswords;
pub(crate) use texts::{host_uses_identity, proxy_identity};
pub use view::{KeyManager, KeyManagerEvent};
