//! "Remember on this device": where the vault key waits between runs.

mod device_key_store;
mod keyring_call;
mod memory_key_store;
mod os_keyring;

pub use device_key_store::*;
pub(crate) use keyring_call::*;
pub use memory_key_store::*;
pub use os_keyring::*;
