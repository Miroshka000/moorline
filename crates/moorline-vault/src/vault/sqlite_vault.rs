use crate::config::{KdfParams, VaultConfig};
use crate::crypto::RecordCipher;
use crate::db::{Db, blocking};
use crate::device_keys::{DeviceKeyStore, KeyringCalls};
use crate::error::{VResult, VaultError};
use moorline_api::event::CoreEvent;
use moorline_api::store::VaultStatus;
use rusqlite::Connection;
use std::sync::{Arc, PoisonError, RwLock, RwLockWriteGuard};
use tokio::sync::broadcast;

enum KeyState {
    Uninitialized,
    Locked,
    /// Holds the vault key; dropping the cipher zeroizes it.
    Unlocked(RecordCipher),
}

struct State {
    keys: KeyState,
    /// Bumped by every lock, so an unlock that started before a lock does not undo it.
    epoch: u64,
}

/// One vault file and its lock state. Implements `Vault`, `HostStore`, `IdentityStore`,
/// `SecretSource`, `KnownHosts` and `AuditLog`; [`crate::VaultParts`] hands it out as each.
pub(crate) struct SqliteVault {
    db: Arc<Db>,
    state: RwLock<State>,
    events: broadcast::Sender<CoreEvent>,
    kdf: KdfParams,
    device_keys: Arc<dyn DeviceKeyStore>,
    keyring: KeyringCalls,
}

impl SqliteVault {
    pub(crate) fn new(db: Db, initialized: bool, config: VaultConfig) -> Self {
        let keys = if initialized {
            KeyState::Locked
        } else {
            KeyState::Uninitialized
        };
        Self {
            db: Arc::new(db),
            state: RwLock::new(State { keys, epoch: 0 }),
            events: config.events,
            kdf: config.kdf,
            device_keys: config.device_keys,
            keyring: KeyringCalls::new(config.device_key_timeout),
        }
    }

    pub(crate) fn status(&self) -> VaultStatus {
        match self.read_state().keys {
            KeyState::Uninitialized => VaultStatus::Uninitialized,
            KeyState::Locked => VaultStatus::Locked,
            KeyState::Unlocked(_) => VaultStatus::Unlocked,
        }
    }

    /// The record cipher while unlocked.
    pub(crate) fn cipher(&self) -> VResult<RecordCipher> {
        match &self.read_state().keys {
            KeyState::Unlocked(cipher) => Ok(cipher.clone()),
            KeyState::Uninitialized | KeyState::Locked => Err(VaultError::Locked),
        }
    }

    /// Runs `f` with the connection and the record cipher on a blocking thread; `Locked` unless
    /// the vault is unlocked.
    pub(crate) async fn with_records<T, F>(&self, f: F) -> VResult<T>
    where
        F: FnOnce(&mut Connection, &RecordCipher) -> VResult<T> + Send + 'static,
        T: Send + 'static,
    {
        let cipher = self.cipher()?;
        let db = Arc::clone(&self.db);
        blocking(move || db.with(|conn| f(conn, &cipher))).await
    }

    pub(crate) fn publish(&self, event: CoreEvent) {
        // `send` fails only when nobody listens yet, which is normal.
        let _no_subscribers_is_fine = self.events.send(event);
    }

    pub(super) fn db(&self) -> Arc<Db> {
        Arc::clone(&self.db)
    }

    pub(super) fn kdf(&self) -> KdfParams {
        self.kdf
    }

    pub(super) fn device_keys(&self) -> Arc<dyn DeviceKeyStore> {
        Arc::clone(&self.device_keys)
    }

    /// Where the device key store calls run, with their timeout.
    pub(super) fn keyring(&self) -> &KeyringCalls {
        &self.keyring
    }

    pub(super) fn epoch(&self) -> u64 {
        self.read_state().epoch
    }

    /// Installs `cipher` unless the vault was locked after `epoch` was read; `Locked` then.
    pub(super) fn set_unlocked(&self, cipher: RecordCipher, epoch: u64) -> VResult<()> {
        let mut state = self.write_state();
        if state.epoch != epoch {
            return Err(VaultError::Locked);
        }
        state.keys = KeyState::Unlocked(cipher);
        Ok(())
    }

    /// Forgets the vault key; `false` when it was not unlocked.
    pub(super) fn set_locked(&self) -> VResult<bool> {
        let mut state = self.write_state();
        let was_unlocked = match state.keys {
            KeyState::Uninitialized => {
                return Err(VaultError::Invalid("the vault is not initialized".into()));
            }
            KeyState::Locked => false,
            KeyState::Unlocked(_) => true,
        };
        state.keys = KeyState::Locked;
        state.epoch += 1;
        Ok(was_unlocked)
    }

    fn read_state(&self) -> std::sync::RwLockReadGuard<'_, State> {
        // Every write of the state is a single assignment: a panic cannot leave it half-done.
        self.state.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_state(&self) -> RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::device_keys::MemoryKeyStore;
    use zeroize::Zeroizing;

    fn vault(initialized: bool) -> (tempfile::TempDir, SqliteVault) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let (events, _) = broadcast::channel(4);
        let mut config = VaultConfig::new(dir.path(), events);
        config.device_keys = Arc::new(MemoryKeyStore::new());
        (dir, SqliteVault::new(db, initialized, config))
    }

    #[test]
    fn a_lock_wins_over_an_unlock_that_started_before_it() {
        let (_dir, vault) = vault(true);
        let cipher = RecordCipher::new(Zeroizing::new([1u8; 32]));
        let started = vault.epoch();
        assert!(!vault.set_locked().unwrap());
        let late = vault.set_unlocked(cipher.clone(), started);
        assert!(matches!(late, Err(VaultError::Locked)));
        assert_eq!(vault.status(), VaultStatus::Locked);
        assert!(matches!(vault.cipher(), Err(VaultError::Locked)));

        vault.set_unlocked(cipher, vault.epoch()).unwrap();
        assert_eq!(vault.status(), VaultStatus::Unlocked);
        assert!(vault.cipher().is_ok());
        assert!(vault.set_locked().unwrap());
    }

    #[test]
    fn an_uninitialized_vault_does_not_lock() {
        let (_dir, vault) = vault(false);
        assert_eq!(vault.status(), VaultStatus::Uninitialized);
        assert!(matches!(vault.set_locked(), Err(VaultError::Invalid(_))));
    }
}
