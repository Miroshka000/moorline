//! Create, lock, unlock, remember on this device, change the master password, reopen.

mod support;

use moorline_api::KError;
use moorline_api::store::VaultStatus;
use moorline_testkit::fixtures::new_host;
use moorline_vault::DeviceKeyStore;
use support::{MASTER, TestVault, secret};

fn vault_id(tv: &TestVault) -> String {
    let raw: Vec<u8> = tv
        .raw()
        .query_row("SELECT value FROM meta WHERE key = 'vault_id'", [], |r| {
            r.get(0)
        })
        .unwrap();
    String::from_utf8(raw).unwrap()
}

#[tokio::test]
async fn a_new_vault_is_uninitialized_until_created() {
    let tv = TestVault::new().await;
    let vault = &tv.parts.vault;
    assert_eq!(vault.status(), VaultStatus::Uninitialized);
    assert!(matches!(
        tv.parts.hosts.hosts().await,
        Err(KError::VaultLocked)
    ));
    assert!(matches!(
        vault.unlock(secret(MASTER), false).await,
        Err(KError::Invalid(_))
    ));
    assert!(matches!(vault.lock().await, Err(KError::Invalid(_))));
    assert!(!vault.unlock_from_keyring().await.unwrap());
    assert!(matches!(
        vault.initialize(secret(""), false).await,
        Err(KError::Invalid(_))
    ));
    vault.initialize(secret(MASTER), false).await.unwrap();
    assert_eq!(vault.status(), VaultStatus::Unlocked);
    assert!(tv.parts.hosts.hosts().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_reopened_vault_starts_locked_and_shares_the_data() {
    let tv = TestVault::unlocked().await;
    let host = new_host("web", "192.0.2.7");
    tv.parts.hosts.upsert_host(host.clone()).await.unwrap();

    let other = tv.reopen().await;
    assert_eq!(other.vault.status(), VaultStatus::Locked);
    assert!(matches!(
        other.vault.initialize(secret("x"), false).await,
        Err(KError::Conflict(_))
    ));
    other.vault.unlock(secret(MASTER), false).await.unwrap();
    assert_eq!(other.hosts.host(host.id).await.unwrap(), host);

    let second = new_host("db", "192.0.2.8");
    other.hosts.upsert_host(second.clone()).await.unwrap();
    assert_eq!(tv.parts.hosts.host(second.id).await.unwrap(), second);
    other.vault.lock().await.unwrap();
    other.vault.lock().await.unwrap();
    assert_eq!(tv.parts.vault.status(), VaultStatus::Unlocked);
}

#[tokio::test]
async fn remember_on_device_unlocks_the_next_start_until_forgotten() {
    let tv = TestVault::new().await;
    tv.parts
        .vault
        .initialize(secret(MASTER), true)
        .await
        .unwrap();
    assert!(tv.keys.load(&vault_id(&tv)).unwrap().is_some());

    let next = tv.reopen().await;
    assert!(next.vault.unlock_from_keyring().await.unwrap());
    assert_eq!(next.vault.status(), VaultStatus::Unlocked);
    assert!(next.vault.unlock_from_keyring().await.unwrap());

    let third = tv.reopen().await;
    third.vault.unlock(secret(MASTER), false).await.unwrap();
    assert!(tv.keys.load(&vault_id(&tv)).unwrap().is_none());
    let fourth = tv.reopen().await;
    assert!(!fourth.vault.unlock_from_keyring().await.unwrap());
    assert_eq!(fourth.vault.status(), VaultStatus::Locked);
}

#[tokio::test]
async fn a_remembered_key_that_does_not_fit_is_forgotten() {
    let tv = TestVault::new().await;
    tv.parts
        .vault
        .initialize(secret(MASTER), true)
        .await
        .unwrap();
    let id = vault_id(&tv);
    tv.keys.save(&id, &[7u8; 32]).unwrap();
    let next = tv.reopen().await;
    assert!(!next.vault.unlock_from_keyring().await.unwrap());
    assert_eq!(next.vault.status(), VaultStatus::Locked);
    assert!(tv.keys.load(&id).unwrap().is_none());
}

#[tokio::test]
async fn a_new_master_keeps_the_data_and_the_remembered_key() {
    let tv = TestVault::new().await;
    tv.parts
        .vault
        .initialize(secret(MASTER), true)
        .await
        .unwrap();
    let host = new_host("web", "192.0.2.7");
    tv.parts.hosts.upsert_host(host.clone()).await.unwrap();
    let vault = &tv.parts.vault;
    assert!(matches!(
        vault.change_master(secret(MASTER), secret("")).await,
        Err(KError::Invalid(_))
    ));
    vault
        .change_master(secret(MASTER), secret("new master"))
        .await
        .unwrap();
    vault.lock().await.unwrap();
    assert!(matches!(
        vault
            .change_master(secret("new master"), secret("other"))
            .await,
        Err(KError::VaultLocked)
    ));

    let next = tv.reopen().await;
    let old = next.vault.unlock(secret(MASTER), false).await;
    assert!(matches!(old, Err(KError::AuthFailed(_))));
    next.vault.unlock(secret("new master"), true).await.unwrap();
    assert_eq!(next.hosts.host(host.id).await.unwrap(), host);
    let after = tv.reopen().await;
    assert!(after.vault.unlock_from_keyring().await.unwrap());
}
