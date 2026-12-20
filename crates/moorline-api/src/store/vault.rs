use crate::KResult;
use crate::secret::Secret;
use async_trait::async_trait;

/// Lock state of the vault. Data (hosts, groups…) is readable only when unlocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultStatus {
    Uninitialized,
    Locked,
    Unlocked,
}

#[async_trait]
pub trait Vault: Send + Sync + 'static {
    fn status(&self) -> VaultStatus;
    /// Create a new vault protected by `master` (Argon2id → KEK wraps a random DEK).
    async fn initialize(&self, master: Secret, remember_on_device: bool) -> KResult<()>;
    async fn unlock(&self, master: Secret, remember_on_device: bool) -> KResult<()>;
    /// Unlock from the OS keyring if the user chose "remember on this device".
    async fn unlock_from_keyring(&self) -> KResult<bool>;
    async fn lock(&self) -> KResult<()>;
    async fn change_master(&self, old: Secret, new: Secret) -> KResult<()>;
}
