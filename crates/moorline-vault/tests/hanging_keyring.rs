//! A device key store that does not answer (a Keychain or Secret Service prompt nobody answers)
//! costs the vault at most its timeout: it stays locked and the master password still opens it.

mod support;

use moorline_api::secret::SecretBytes;
use moorline_api::store::VaultStatus;
use moorline_api::{KError, KResult};
use moorline_vault::{DeviceKeyStore, MemoryKeyStore, VaultConfig, VaultParts};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use support::{FAST_KDF, MASTER, TestVault, secret};

const SHORT: Duration = Duration::from_millis(200);
/// Far longer than [`SHORT`]: a call that takes this long ignored the timeout.
const HUNG: Duration = Duration::from_secs(20);

/// Answers like `inner`, but only once [`Release::open`] was called.
struct HangingKeyStore {
    inner: Arc<MemoryKeyStore>,
    gate: Arc<(Mutex<bool>, Condvar)>,
}

/// Lets the hanging calls finish when dropped, so a failing test does not leave threads behind.
struct Release(Arc<(Mutex<bool>, Condvar)>);

impl Release {
    fn open(&self) {
        let (open, wake) = &*self.0;
        *open.lock().unwrap_or_else(PoisonError::into_inner) = true;
        wake.notify_all();
    }
}

impl Drop for Release {
    fn drop(&mut self) {
        self.open();
    }
}

impl HangingKeyStore {
    fn new(inner: Arc<MemoryKeyStore>) -> (Self, Release) {
        let gate = Arc::new((Mutex::new(false), Condvar::new()));
        let release = Release(Arc::clone(&gate));
        (Self { inner, gate }, release)
    }

    fn wait(&self) {
        let (open, wake) = &*self.gate;
        let mut guard = open.lock().unwrap_or_else(PoisonError::into_inner);
        while !*guard {
            guard = wake.wait(guard).unwrap_or_else(PoisonError::into_inner);
        }
    }
}

impl DeviceKeyStore for HangingKeyStore {
    fn load(&self, vault_id: &str) -> KResult<Option<SecretBytes>> {
        self.wait();
        self.inner.load(vault_id)
    }

    fn save(&self, vault_id: &str, key: &[u8]) -> KResult<()> {
        self.wait();
        self.inner.save(vault_id, key)
    }

    fn forget(&self, vault_id: &str) -> KResult<()> {
        self.wait();
        self.inner.forget(vault_id)
    }
}

/// The vault of `tv` opened again over a keyring that hangs until the returned [`Release`].
async fn reopen_hanging(tv: &TestVault) -> (VaultParts, Release) {
    let (store, release) = HangingKeyStore::new(Arc::clone(&tv.keys));
    let mut config = VaultConfig::new(tv.dir.path(), tv.events.clone());
    config.kdf = FAST_KDF;
    config.device_keys = Arc::new(store);
    config.device_key_timeout = SHORT;
    (moorline_vault::open(config).await.unwrap(), release)
}

#[tokio::test]
async fn a_keyring_that_does_not_answer_leaves_the_vault_locked() {
    let tv = TestVault::new().await;
    tv.parts
        .vault
        .initialize(secret(MASTER), true)
        .await
        .unwrap();
    let (parts, release) = reopen_hanging(&tv).await;

    let attempt = tokio::time::timeout(HUNG, parts.vault.unlock_from_keyring())
        .await
        .expect("unlock_from_keyring waits for the keyring at most its timeout");
    assert!(matches!(attempt, Err(KError::Io(_))), "{attempt:?}");
    assert_eq!(parts.vault.status(), VaultStatus::Locked);

    // The unlock screen asks again: while the first call hangs, the answer comes at once.
    let started = std::time::Instant::now();
    let again = parts.vault.unlock_from_keyring().await;
    assert!(matches!(again, Err(KError::Io(_))), "{again:?}");
    assert!(
        started.elapsed() < SHORT,
        "no second wait for a hung keyring"
    );

    // The remembered key arrives after the vault gave up on it: it must not unlock behind the
    // user's back.
    release.open();
    tokio::time::sleep(SHORT).await;
    assert_eq!(parts.vault.status(), VaultStatus::Locked);
}

#[tokio::test]
async fn the_master_password_unlocks_while_the_keyring_hangs() {
    let tv = TestVault::unlocked().await;
    let (parts, _release) = reopen_hanging(&tv).await;
    for remember in [true, false] {
        parts.vault.lock().await.unwrap();
        tokio::time::timeout(HUNG, parts.vault.unlock(secret(MASTER), remember))
            .await
            .expect("unlock waits for the keyring at most its timeout")
            .unwrap();
        assert_eq!(parts.vault.status(), VaultStatus::Unlocked);
    }
}
