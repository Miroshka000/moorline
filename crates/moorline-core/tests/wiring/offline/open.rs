//! What `open` makes of the folders and the key remembered on this device.

use crate::support::{MASTER, Rig, secret};
use moorline_api::paths::VAULT_FILE_NAME;
use moorline_api::secret::SecretBytes;
use moorline_api::settings::Settings;
use moorline_api::store::VaultStatus;
use moorline_api::{KError, KResult};
use moorline_core::DeviceKeyStore;
use moorline_testkit::fixtures::new_host;
use std::sync::Arc;

#[tokio::test]
async fn a_new_folder_opens_an_empty_vault_and_default_settings() {
    let rig = Rig::new();
    let core = rig.open().await;
    assert_eq!(core.vault.status(), VaultStatus::Uninitialized);
    assert!(rig.data_dir().join(VAULT_FILE_NAME).is_file());
    assert_eq!(core.settings.get(), Settings::default());
    let hosts = core.hosts.hosts().await;
    assert!(matches!(hosts, Err(KError::VaultLocked)), "{hosts:?}");
    assert!(core.sessions.sessions().is_empty());
    assert!(core.transfers.list().is_empty());
    assert!(core.forwards.list().is_empty());
}

#[tokio::test]
async fn the_vault_opens_with_the_key_remembered_on_this_device() {
    let (rig, core) = Rig::unlocked().await;
    let host = new_host("web-1", "10.0.0.5");
    core.hosts.upsert_host(host.clone()).await.unwrap();
    core.vault.lock().await.unwrap();
    drop(core);
    for headless in [false, true] {
        let core = rig.try_open(headless, rig.keys.clone()).await.unwrap();
        assert_eq!(
            core.vault.status(),
            VaultStatus::Unlocked,
            "headless: {headless}"
        );
        assert_eq!(core.hosts.host(host.id).await.unwrap().address, "10.0.0.5");
    }
}

#[tokio::test]
async fn a_vault_not_remembered_stays_locked_until_its_master_password() {
    let rig = Rig::new();
    let core = rig.open().await;
    core.vault.initialize(secret(MASTER), false).await.unwrap();
    drop(core);
    let core = rig.open().await;
    assert_eq!(core.vault.status(), VaultStatus::Locked);
    let hosts = core.hosts.hosts().await;
    assert!(matches!(hosts, Err(KError::VaultLocked)), "{hosts:?}");
    let wrong = core.vault.unlock(secret("not it"), false).await;
    assert!(matches!(wrong, Err(KError::AuthFailed(_))), "{wrong:?}");
    core.vault.unlock(secret(MASTER), false).await.unwrap();
    assert!(core.hosts.hosts().await.unwrap().is_empty());
}

/// A device key store that never answers, like a Linux session without Secret Service.
struct BrokenKeyring;

fn no_keyring() -> KError {
    KError::Io("OS keyring: no keyring on this system".into())
}

impl DeviceKeyStore for BrokenKeyring {
    fn load(&self, _vault_id: &str) -> KResult<Option<SecretBytes>> {
        Err(no_keyring())
    }

    fn save(&self, _vault_id: &str, _key: &[u8]) -> KResult<()> {
        Err(no_keyring())
    }

    fn forget(&self, _vault_id: &str) -> KResult<()> {
        Err(no_keyring())
    }
}

#[tokio::test]
async fn a_keyring_that_fails_leaves_the_vault_locked_but_usable() {
    let (rig, core) = Rig::unlocked().await;
    drop(core);
    let core = rig
        .try_open(false, Arc::new(BrokenKeyring))
        .await
        .expect("the core opens without a keyring");
    assert_eq!(core.vault.status(), VaultStatus::Locked);
    core.vault.unlock(secret(MASTER), true).await.unwrap();
    assert_eq!(core.vault.status(), VaultStatus::Unlocked);
}

/// A device key store that never answers, like a Keychain or Secret Service prompt nobody sees.
struct SilentKeyring;

impl SilentKeyring {
    fn hang() -> ! {
        loop {
            std::thread::park();
        }
    }
}

impl DeviceKeyStore for SilentKeyring {
    fn load(&self, _vault_id: &str) -> KResult<Option<SecretBytes>> {
        Self::hang()
    }

    fn save(&self, _vault_id: &str, _key: &[u8]) -> KResult<()> {
        Self::hang()
    }

    fn forget(&self, _vault_id: &str) -> KResult<()> {
        Self::hang()
    }
}

/// Paused time: the keyring timeout passes as soon as nothing else is left to do.
#[tokio::test(start_paused = true)]
async fn a_keyring_that_does_not_answer_leaves_the_vault_locked_after_its_timeout() {
    let (rig, core) = Rig::unlocked().await;
    drop(core);
    for headless in [false, true] {
        let core = rig
            .try_open(headless, Arc::new(SilentKeyring))
            .await
            .expect("the core opens while the keyring hangs");
        assert_eq!(
            core.vault.status(),
            VaultStatus::Locked,
            "headless: {headless}"
        );
        core.vault.unlock(secret(MASTER), true).await.unwrap();
        assert_eq!(core.vault.status(), VaultStatus::Unlocked);
    }
}
