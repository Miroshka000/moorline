use super::master_key::{self, Opened, check_new_master};
use super::{SqliteVault, device_unlock};
use crate::db::blocking;
use crate::error::VResult;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::secret::Secret;
use moorline_api::store::{Vault, VaultStatus};

/// Lock state machine. `unlock(…, remember_on_device)` saves the vault key in the device key
/// store when `true` and forgets a saved one when `false`; a failing keyring only logs a warning,
/// the vault stays unlocked. Every keyring call waits at most `VaultConfig::device_key_timeout`:
/// `unlock_from_keyring` then fails with `Io` and the vault stays locked. `lock` on a locked
/// vault does nothing.
#[async_trait]
impl Vault for SqliteVault {
    fn status(&self) -> VaultStatus {
        SqliteVault::status(self)
    }

    async fn initialize(&self, master: Secret, remember_on_device: bool) -> KResult<()> {
        check_new_master(master.expose().as_bytes())?;
        let (db, params, epoch) = (self.db(), self.kdf(), self.epoch());
        let opened =
            blocking(move || master_key::create(&db, master.expose().as_bytes(), params)).await?;
        tracing::info!("vault created");
        self.finish_unlock(opened, remember_on_device, epoch)
            .await?;
        Ok(())
    }

    async fn unlock(&self, master: Secret, remember_on_device: bool) -> KResult<()> {
        let (db, wanted, epoch) = (self.db(), self.kdf(), self.epoch());
        let opened =
            blocking(move || master_key::unlock(&db, master.expose().as_bytes(), wanted)).await?;
        self.finish_unlock(opened, remember_on_device, epoch)
            .await?;
        Ok(())
    }

    async fn unlock_from_keyring(&self) -> KResult<bool> {
        if SqliteVault::status(self) == VaultStatus::Unlocked {
            return Ok(true);
        }
        let (db, keys, epoch) = (self.db(), self.device_keys(), self.epoch());
        let load = move || device_unlock::load(&db, keys.as_ref());
        let Some(cipher) = self.keyring().run(load).await? else {
            return Ok(false);
        };
        self.set_unlocked(cipher, epoch)?;
        tracing::info!("vault unlocked with the key remembered on this device");
        self.publish(CoreEvent::VaultUnlocked);
        Ok(true)
    }

    async fn lock(&self) -> KResult<()> {
        if self.set_locked()? {
            tracing::info!("vault locked");
            self.publish(CoreEvent::VaultLocked);
        }
        Ok(())
    }

    async fn change_master(&self, old: Secret, new: Secret) -> KResult<()> {
        check_new_master(new.expose().as_bytes())?;
        let current = self.cipher()?;
        let (db, wanted) = (self.db(), self.kdf());
        blocking(move || {
            let (old, new) = (old.expose().as_bytes(), new.expose().as_bytes());
            master_key::change(&db, &current, old, new, wanted)
        })
        .await?;
        tracing::info!("vault master password changed");
        Ok(())
    }
}

impl SqliteVault {
    async fn finish_unlock(&self, opened: Opened, remember: bool, epoch: u64) -> VResult<()> {
        let Opened { cipher, vault_id } = opened;
        self.set_unlocked(cipher.clone(), epoch)?;
        let keys = self.device_keys();
        let remembered = self
            .keyring()
            .run(move || device_unlock::remember(keys.as_ref(), &vault_id, &cipher, remember))
            .await;
        if let Err(error) = remembered {
            tracing::warn!(%error, remember, "could not update the key remembered on this device");
        }
        tracing::info!("vault unlocked");
        self.publish(CoreEvent::VaultUnlocked);
        Ok(())
    }
}
