use super::VaultGate;
use crate::sync::publish;
use async_trait::async_trait;
use moorline_api::event::CoreEvent;
use moorline_api::secret::Secret;
use moorline_api::store::{Vault, VaultStatus};
use moorline_api::{KError, KResult};
use tokio::sync::broadcast;

/// Master password of the vaults that [`crate::FakeCore`] builds.
pub const FAKE_MASTER_PASSWORD: &str = "moorline";

/// In-memory [`Vault`]: no crypto, the same state machine and errors as the real one.
/// - `initialize` on an existing vault, `unlock` before `initialize`: `KError::Invalid`;
/// - a wrong master password: `KError::AuthFailed`;
/// - `unlock_from_keyring`: `Ok(true)` after an unlock or initialize with `remember_on_device`;
/// - publishes `VaultUnlocked` / `VaultLocked`.
pub struct FakeVault {
    gate: VaultGate,
    events: broadcast::Sender<CoreEvent>,
}

impl FakeVault {
    pub fn new(gate: VaultGate, events: broadcast::Sender<CoreEvent>) -> Self {
        Self { gate, events }
    }

    /// The lock state shared with the fake stores.
    pub fn gate(&self) -> &VaultGate {
        &self.gate
    }

    fn open(&self, remember: bool) {
        {
            let mut state = self.gate.state();
            state.status = VaultStatus::Unlocked;
            state.remembered |= remember;
        }
        publish(&self.events, CoreEvent::VaultUnlocked);
    }

    fn check_master(&self, master: &Secret) -> KResult<()> {
        let state = self.gate.state();
        match &state.master {
            None => Err(KError::Invalid("the vault is not initialized".into())),
            Some(expected) if expected == master.expose() => Ok(()),
            Some(_) => Err(KError::AuthFailed("wrong master password".into())),
        }
    }
}

#[async_trait]
impl Vault for FakeVault {
    fn status(&self) -> VaultStatus {
        self.gate.status()
    }

    async fn initialize(&self, master: Secret, remember_on_device: bool) -> KResult<()> {
        {
            let mut state = self.gate.state();
            if state.master.is_some() {
                return Err(KError::Invalid("the vault already exists".into()));
            }
            state.master = Some(master.expose().to_owned());
        }
        self.open(remember_on_device);
        Ok(())
    }

    async fn unlock(&self, master: Secret, remember_on_device: bool) -> KResult<()> {
        self.check_master(&master)?;
        self.open(remember_on_device);
        Ok(())
    }

    async fn unlock_from_keyring(&self) -> KResult<bool> {
        if !self.gate.state().remembered {
            return Ok(false);
        }
        self.open(false);
        Ok(true)
    }

    async fn lock(&self) -> KResult<()> {
        {
            let mut state = self.gate.state();
            if state.status == VaultStatus::Uninitialized {
                return Err(KError::Invalid("the vault is not initialized".into()));
            }
            state.status = VaultStatus::Locked;
        }
        publish(&self.events, CoreEvent::VaultLocked);
        Ok(())
    }

    async fn change_master(&self, old: Secret, new: Secret) -> KResult<()> {
        self.gate.check()?;
        self.check_master(&old)?;
        self.gate.state().master = Some(new.expose().to_owned());
        Ok(())
    }
}
