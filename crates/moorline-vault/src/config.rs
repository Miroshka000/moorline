use crate::device_keys::{DeviceKeyStore, OsKeyring};
use moorline_api::event::CoreEvent;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

/// Argon2id cost of the key that wraps the vault key. Kept in `meta` next to the salt, so a vault
/// made with older parameters still opens; unlocking raises them to the configured ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    /// Memory in KiB.
    pub memory_kib: u32,
    /// Passes over the memory (`t`).
    pub iterations: u32,
    /// Lanes (`p`).
    pub parallelism: u32,
}

impl Default for KdfParams {
    /// ARCHITECTURE §6: m = 64 MiB, t = 3, p = 1.
    fn default() -> Self {
        Self {
            memory_kib: 64 * 1024,
            iterations: 3,
            parallelism: 1,
        }
    }
}

/// Input of [`crate::open()`].
pub struct VaultConfig {
    /// Folder that holds `vault.sqlite` (created when missing), normally `<data_dir>/moorline`.
    pub data_dir: PathBuf,
    /// The core event bus.
    pub events: broadcast::Sender<CoreEvent>,
    /// Cost of new and changed master passwords.
    pub kdf: KdfParams,
    /// Where "remember on this device" keeps the vault key.
    pub device_keys: Arc<dyn DeviceKeyStore>,
}

impl VaultConfig {
    /// Default cost and the OS keyring.
    pub fn new(data_dir: impl Into<PathBuf>, events: broadcast::Sender<CoreEvent>) -> Self {
        Self {
            data_dir: data_dir.into(),
            events,
            kdf: KdfParams::default(),
            device_keys: Arc::new(OsKeyring),
        }
    }
}
