use crate::config::VaultConfig;
use crate::db::{Db, blocking, meta};
use crate::vault::SqliteVault;
use moorline_api::KResult;
use moorline_api::store::{AuditLog, HostStore, IdentityStore, KnownHosts, SecretSource, Vault};
use std::sync::Arc;

/// Every view of one vault file: `vault`, `hosts`, `identities`, `known_hosts` and `audit` go into
/// `Core`; `secrets` goes only to the `moorline-ssh` constructor.
#[derive(Clone)]
pub struct VaultParts {
    /// Lock state, master password, "remember on this device".
    pub vault: Arc<dyn Vault>,
    /// Hosts, groups, snippets, saved forwards, agent settings.
    pub hosts: Arc<dyn HostStore>,
    /// Identities as the UI lists them; keys and passwords go in, never out.
    pub identities: Arc<dyn IdentityStore>,
    /// Keys and passwords: for the `moorline-ssh` constructor only, never `Core`.
    pub secrets: Arc<dyn SecretSource>,
    /// Trusted host keys.
    pub known_hosts: Arc<dyn KnownHosts>,
    /// The agent audit chain.
    pub audit: Arc<dyn AuditLog>,
}

/// Opens `vault.sqlite` in `config.data_dir`, creating the folder and the file when missing. The
/// vault starts locked, or uninitialized for a new file: `Vault::initialize` creates it.
pub async fn open(config: VaultConfig) -> KResult<VaultParts> {
    let dir = config.data_dir.clone();
    let (db, initialized) = blocking(move || {
        let db = Db::open(&dir)?;
        let initialized = db.with(|conn| Ok(meta::get(conn, meta::WRAPPED_DEK)?.is_some()))?;
        Ok((db, initialized))
    })
    .await?;
    tracing::debug!(initialized, "vault file opened");
    let vault = Arc::new(SqliteVault::new(db, initialized, config));
    Ok(VaultParts {
        vault: vault.clone(),
        hosts: vault.clone(),
        identities: vault.clone(),
        secrets: vault.clone(),
        known_hosts: vault.clone(),
        audit: vault,
    })
}
