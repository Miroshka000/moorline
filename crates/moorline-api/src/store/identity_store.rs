use crate::KResult;
use crate::ids::IdentityId;
use crate::model::{Identity, IdentityKind};
use crate::secret::{Secret, SecretBytes};
use async_trait::async_trait;

/// Identities as the UI sees them. Secret material goes in through `add_identity` but never
/// comes back out here: see [`SecretSource`].
#[async_trait]
pub trait IdentityStore: Send + Sync + 'static {
    async fn identities(&self) -> KResult<Vec<Identity>>;
    async fn add_identity(
        &self,
        label: String,
        kind: IdentityKind,
        private_key: Option<SecretBytes>,
        secret: Option<Secret>,
    ) -> KResult<IdentityId>;
    async fn delete_identity(&self, id: IdentityId) -> KResult<()>;
    /// Generate ed25519 (default) keypair inside the vault, return public key text.
    async fn generate_key(&self, label: String) -> KResult<(IdentityId, String)>;
}

/// Secret material for authentication. Handed to the `moorline-ssh` constructor and, apart from
/// the `Core`, to the window that shows a saved password to the user; never part of `Core`, so no
/// agent code can reach it.
#[async_trait]
pub trait SecretSource: Send + Sync + 'static {
    /// OpenSSH private key bytes (for `StoredKey` / `Certificate`).
    async fn private_key(&self, id: IdentityId) -> KResult<SecretBytes>;
    /// Password or key passphrase.
    async fn secret(&self, id: IdentityId) -> KResult<Option<Secret>>;
}
