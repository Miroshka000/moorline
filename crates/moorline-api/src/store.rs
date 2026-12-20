//! Persistence. Implemented by `moorline-vault` (SQLite + Argon2id + XChaCha20-Poly1305 + OS keyring).

use crate::KResult;
use crate::agent::AgentSettings;
use crate::ids::*;
use crate::model::*;
use crate::secret::{Secret, SecretBytes};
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

#[async_trait]
pub trait HostStore: Send + Sync + 'static {
    async fn hosts(&self) -> KResult<Vec<Host>>;
    async fn host(&self, id: HostId) -> KResult<Host>;
    async fn upsert_host(&self, host: Host) -> KResult<()>;
    async fn delete_host(&self, id: HostId) -> KResult<()>;
    async fn groups(&self) -> KResult<Vec<Group>>;
    async fn upsert_group(&self, g: Group) -> KResult<()>;
    async fn delete_group(&self, id: GroupId) -> KResult<()>;
    async fn snippets(&self) -> KResult<Vec<Snippet>>;
    async fn upsert_snippet(&self, s: Snippet) -> KResult<()>;
    async fn delete_snippet(&self, id: SnippetId) -> KResult<()>;
    async fn forwards(&self) -> KResult<Vec<(ForwardId, crate::forward::ForwardSpec)>>;
    async fn upsert_forward(&self, id: ForwardId, spec: crate::forward::ForwardSpec)
    -> KResult<()>;
    async fn delete_forward(&self, id: ForwardId) -> KResult<()>;
    /// Agent permissions (default mode, rules, sensitive paths). Encrypted like every record,
    /// so only an unlocked vault — never an agent tool — can change them.
    async fn agent_settings(&self) -> KResult<AgentSettings>;
    async fn set_agent_settings(&self, settings: AgentSettings) -> KResult<()>;
}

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

/// Secret material for authentication. Handed only to the `moorline-ssh` constructor and never
/// part of `Core`, so no UI or agent code can reach it.
#[async_trait]
pub trait SecretSource: Send + Sync + 'static {
    /// OpenSSH private key bytes (for `StoredKey` / `Certificate`).
    async fn private_key(&self, id: IdentityId) -> KResult<SecretBytes>;
    /// Password or key passphrase.
    async fn secret(&self, id: IdentityId) -> KResult<Option<Secret>>;
}

/// Trusted host keys: by `HostId` for saved hosts, by endpoint for the rest (see [`KnownHost`]).
#[async_trait]
pub trait KnownHosts: Send + Sync + 'static {
    async fn lookup(&self, host: Option<HostId>, endpoint: &str) -> KResult<Vec<KnownHost>>;
    async fn save(&self, entry: KnownHost) -> KResult<()>;
    async fn remove(&self, host: Option<HostId>, endpoint: &str) -> KResult<()>;
}

/// Append-only, hash-chained audit log for agent actions.
#[async_trait]
pub trait AuditLog: Send + Sync + 'static {
    async fn append(&self, entry: AuditEntry) -> KResult<AuditEntry>;
    async fn tail(&self, limit: usize, before_seq: Option<u64>) -> KResult<Vec<AuditEntry>>;
    /// Recompute the chain; `Err` names the first broken seq.
    async fn verify(&self) -> KResult<()>;
}

/// Import from `~/.ssh/config` (and later other clients). Implemented by `moorline-config`.
pub trait SshConfigImporter: Send + Sync {
    /// Parse without saving: UI shows a preview, user picks what to import.
    fn preview(&self, path: &std::path::Path) -> KResult<ImportPreview>;
}

#[derive(Debug, Clone)]
pub struct ImportPreview {
    pub hosts: Vec<Host>,
    /// Key files referenced by `IdentityFile`, to be added as `IdentityKind::KeyFile`.
    pub key_files: Vec<String>,
    /// Directives we understood but don't support yet (shown to the user).
    pub warnings: Vec<String>,
}
