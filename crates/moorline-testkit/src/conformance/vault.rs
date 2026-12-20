//! `vault`: the lock state machine. Rules: `initialize` on an existing vault fails (`Invalid` or
//! `Conflict`); a wrong master password is `AuthFailed` and changes nothing; `lock`/`unlock`
//! publish `VaultLocked`/`VaultUnlocked`; after `change_master` only the new password unlocks.

use super::{EventProbe, ok};
use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::secret::Secret;
use moorline_api::store::{Vault, VaultStatus};
use tokio::sync::broadcast;

const SUITE: &str = "vault";

/// The vault behind a store under test: unlocked when a suite starts, and unlocked again when
/// it ends.
pub struct VaultFixture<'a> {
    pub vault: &'a dyn Vault,
    /// The master password the vault was created with.
    pub master: &'a str,
}

impl VaultFixture<'_> {
    pub(crate) async fn lock(&self, suite: &str) {
        ok(self.vault.lock().await, &format!("{suite}: lock"));
    }

    pub(crate) async fn unlock(&self, suite: &str) {
        let master = Secret::new(self.master.to_owned());
        let unlocked = self.vault.unlock(master, false).await;
        ok(unlocked, &format!("{suite}: unlock"));
    }
}

fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

/// Runs the `vault` suite. The vault is unlocked with `fx.master` before and after.
pub async fn vault(fx: &VaultFixture<'_>, events: &broadcast::Sender<CoreEvent>) {
    assert_eq!(
        fx.vault.status(),
        VaultStatus::Unlocked,
        "{SUITE}: starts unlocked"
    );
    let again = fx.vault.initialize(secret("other"), false).await;
    expect_err!(
        again,
        KError::Invalid(_) | KError::Conflict(_),
        "{SUITE}: initialize an existing vault"
    );
    lock_cycle(fx, events).await;
    master_change(fx).await;
}

async fn lock_cycle(fx: &VaultFixture<'_>, events: &broadcast::Sender<CoreEvent>) {
    let mut probe = EventProbe::new(events);
    fx.lock(SUITE).await;
    assert_eq!(fx.vault.status(), VaultStatus::Locked, "{SUITE}: lock");
    probe
        .expect("vault: VaultLocked event", |e| {
            matches!(e, CoreEvent::VaultLocked)
        })
        .await;
    let wrong = fx.vault.unlock(secret("wrong"), false).await;
    expect_err!(
        wrong,
        KError::AuthFailed(_),
        "{SUITE}: a wrong master password"
    );
    let status = fx.vault.status();
    assert_eq!(
        status,
        VaultStatus::Locked,
        "{SUITE}: a wrong master keeps it locked"
    );
    fx.unlock(SUITE).await;
    assert_eq!(fx.vault.status(), VaultStatus::Unlocked, "{SUITE}: unlock");
    probe
        .expect("vault: VaultUnlocked event", |e| {
            matches!(e, CoreEvent::VaultUnlocked)
        })
        .await;
}

async fn master_change(fx: &VaultFixture<'_>) {
    let changed = format!("{}-changed", fx.master);
    let wrong = fx
        .vault
        .change_master(secret("wrong"), secret(&changed))
        .await;
    expect_err!(
        wrong,
        KError::AuthFailed(_),
        "{SUITE}: change_master with a wrong old password"
    );
    let change = fx
        .vault
        .change_master(secret(fx.master), secret(&changed))
        .await;
    ok(change, "vault: change_master");
    fx.lock(SUITE).await;
    let old = fx.vault.unlock(secret(fx.master), false).await;
    expect_err!(
        old,
        KError::AuthFailed(_),
        "{SUITE}: the old master after a change"
    );
    let new = fx.vault.unlock(secret(&changed), false).await;
    ok(new, "vault: the new master after a change");
    let back = fx
        .vault
        .change_master(secret(&changed), secret(fx.master))
        .await;
    ok(back, "vault: change the master back");
}
