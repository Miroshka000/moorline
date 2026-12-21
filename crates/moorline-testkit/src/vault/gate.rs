use crate::sync::locked;
use moorline_api::secret::Secret;
use moorline_api::store::VaultStatus;
use moorline_api::{KError, KResult};
use std::sync::{Arc, Mutex};

/// Lock state shared by [`super::FakeVault`] and the fake stores behind it: while the vault is
/// not unlocked, every store call fails with `KError::VaultLocked`, as with the real vault.
#[derive(Debug, Clone)]
pub struct VaultGate(Arc<Mutex<GateState>>);

#[derive(Debug)]
pub(super) struct GateState {
    pub(super) status: VaultStatus,
    /// `None` until the vault is initialized. A `Secret`, so `Debug` of the gate hides it.
    pub(super) master: Option<Secret>,
    /// "Remember on this device": `unlock_from_keyring` succeeds.
    pub(super) remembered: bool,
}

impl VaultGate {
    /// An unlocked vault protected by `master`.
    pub fn unlocked(master: &str) -> Self {
        Self::with(VaultStatus::Unlocked, Some(master))
    }

    /// A locked vault protected by `master`.
    pub fn locked(master: &str) -> Self {
        Self::with(VaultStatus::Locked, Some(master))
    }

    /// No vault yet: `Vault::initialize` creates it.
    pub fn uninitialized() -> Self {
        Self::with(VaultStatus::Uninitialized, None)
    }

    fn with(status: VaultStatus, master: Option<&str>) -> Self {
        Self(Arc::new(Mutex::new(GateState {
            status,
            master: master.map(|m| Secret::new(m.to_owned())),
            remembered: false,
        })))
    }

    pub fn status(&self) -> VaultStatus {
        locked(&self.0).status
    }

    /// `Ok` only while the vault is unlocked.
    pub fn check(&self) -> KResult<()> {
        match self.status() {
            VaultStatus::Unlocked => Ok(()),
            VaultStatus::Locked | VaultStatus::Uninitialized => Err(KError::VaultLocked),
        }
    }

    pub(super) fn state(&self) -> std::sync::MutexGuard<'_, GateState> {
        locked(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::VaultGate;

    #[test]
    fn debug_hides_the_master_password() {
        let gate = VaultGate::unlocked("hunter2-master");
        let printed = format!("{gate:?}");
        assert!(!printed.contains("hunter2-master"), "{printed}");
    }
}
