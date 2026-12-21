//! The vault: opened, then unlocked with the key the user let this device remember.

use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::store::{Vault, VaultStatus};
use moorline_vault::{DEVICE_KEY_TIMEOUT, DeviceKeyStore, KdfParams, VaultConfig, VaultParts};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::broadcast;

/// Opens `<data_dir>/vault.sqlite` (created when missing) and, when it is locked, unlocks it from
/// `device_keys`: a headless agent host has no other way in, the window skips the password.
pub(crate) async fn open_vault(
    data_dir: &Path,
    kdf: KdfParams,
    device_keys: Arc<dyn DeviceKeyStore>,
    events: &broadcast::Sender<CoreEvent>,
) -> KResult<VaultParts> {
    let parts = moorline_vault::open(VaultConfig {
        data_dir: data_dir.to_path_buf(),
        events: events.clone(),
        kdf,
        device_keys,
        device_key_timeout: DEVICE_KEY_TIMEOUT,
    })
    .await?;
    unlock_from_keyring(parts.vault.as_ref()).await;
    Ok(parts)
}

/// A keyring that fails, or does not answer in [`DEVICE_KEY_TIMEOUT`], only leaves the vault
/// locked: the window can still ask for the master password, and a headless host answers
/// `VaultLocked` until it does.
async fn unlock_from_keyring(vault: &dyn Vault) {
    if vault.status() != VaultStatus::Locked {
        return;
    }
    match vault.unlock_from_keyring().await {
        // The vault logs the unlock itself.
        Ok(true) => {}
        Ok(false) => {
            tracing::info!("no vault key remembered on this device: the vault stays locked")
        }
        Err(error) => tracing::warn!(
            %error,
            "the vault key could not be read from the OS keyring: the vault stays locked"
        ),
    }
}
