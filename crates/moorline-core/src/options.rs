//! [`CoreOptions`]: how the backends behave beyond what `CoreConfig` says.

use std::fmt;
use std::sync::Arc;

pub use moorline_ssh::{ReconnectPolicy, SshOptions, SystemAgent};
pub use moorline_vault::{DeviceKeyStore, KdfParams, MemoryKeyStore, OsKeyring};

/// Behaviour of the backends; [`CoreOptions::default`] is what the app runs with. Tests keep the
/// vault key in a [`MemoryKeyStore`], make Argon2id cheap and keep SSH off the user's own agent
/// and keys.
pub struct CoreOptions {
    /// Where "remember on this device" keeps the vault key: the OS keyring by default.
    pub device_keys: Arc<dyn DeviceKeyStore>,
    /// Argon2id cost of new and changed master passwords (ARCHITECTURE §6 by default).
    pub kdf: KdfParams,
    /// System agent, default keys, timeouts, keepalive and reconnects of SSH sessions.
    pub ssh: SshOptions,
}

impl Default for CoreOptions {
    fn default() -> Self {
        Self {
            device_keys: Arc::new(OsKeyring),
            kdf: KdfParams::default(),
            ssh: SshOptions::default(),
        }
    }
}

impl fmt::Debug for CoreOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CoreOptions")
            .field("kdf", &self.kdf)
            .field("ssh", &self.ssh)
            .finish_non_exhaustive()
    }
}
