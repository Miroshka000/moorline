//! Shared setup of the vault's integration tests: a vault in a temp folder with cheap Argon2id
//! and an in-memory device key store, and raw access to its SQLite file.
#![allow(dead_code)] // every test binary uses a different part of this module

pub mod ppk;

use moorline_api::event::{CoreEvent, EVENT_BUS_CAPACITY};
use moorline_api::secret::Secret;
use moorline_api::store::VaultStatus;
use moorline_vault::{KdfParams, MemoryKeyStore, VaultConfig, VaultParts};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;

pub const MASTER: &str = "correct horse battery staple";
/// Argon2id cheap enough for tests; the app uses `KdfParams::default()`.
pub const FAST_KDF: KdfParams = KdfParams {
    memory_kib: 64,
    iterations: 1,
    parallelism: 1,
};

pub fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

/// A vault folder, its bus and its device key store.
pub struct TestVault {
    pub dir: tempfile::TempDir,
    pub events: broadcast::Sender<CoreEvent>,
    pub keys: Arc<MemoryKeyStore>,
    pub parts: VaultParts,
}

impl TestVault {
    /// A new, uninitialized vault.
    pub async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let (events, _) = broadcast::channel(EVENT_BUS_CAPACITY);
        let keys = Arc::new(MemoryKeyStore::new());
        let parts = open(dir.path(), &events, &keys).await;
        Self {
            dir,
            events,
            keys,
            parts,
        }
    }

    /// A vault initialized with [`MASTER`] and unlocked.
    pub async fn unlocked() -> Self {
        let tv = Self::new().await;
        tv.parts
            .vault
            .initialize(secret(MASTER), false)
            .await
            .unwrap();
        assert_eq!(tv.parts.vault.status(), VaultStatus::Unlocked);
        tv
    }

    /// Another connection to the same file, like a second process would open (shares the bus
    /// and the device key store).
    pub async fn reopen(&self) -> VaultParts {
        open(self.dir.path(), &self.events, &self.keys).await
    }

    pub fn file(&self) -> PathBuf {
        self.dir.path().join(moorline_api::paths::VAULT_FILE_NAME)
    }

    /// A raw connection to the vault file, as an attacker with file access has.
    pub fn raw(&self) -> rusqlite::Connection {
        let conn = rusqlite::Connection::open(self.file()).unwrap();
        conn.busy_timeout(std::time::Duration::from_secs(10))
            .unwrap();
        conn
    }
}

pub async fn open(
    dir: &Path,
    events: &broadcast::Sender<CoreEvent>,
    keys: &Arc<MemoryKeyStore>,
) -> VaultParts {
    let mut config = VaultConfig::new(dir, events.clone());
    config.kdf = FAST_KDF;
    config.device_keys = keys.clone();
    moorline_vault::open(config).await.unwrap()
}
