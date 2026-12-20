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

/// The encrypted store. A random DEK encrypts **every** record (XChaCha20-Poly1305, own nonce,
/// AAD = table ‖ id ‖ schema version); only `id`, `updated_at` and `deleted` stay readable. The
/// DEK is wrapped by a KEK = Argon2id(master); the Argon2 parameters are kept in `meta`, so they
/// can be raised later without breaking old vaults.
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
