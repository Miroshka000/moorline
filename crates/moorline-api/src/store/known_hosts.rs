use crate::KResult;
use crate::ids::HostId;
use crate::model::KnownHost;
use async_trait::async_trait;

/// Trusted host keys: by `HostId` for saved hosts, by endpoint for the rest (see [`KnownHost`]).
#[async_trait]
pub trait KnownHosts: Send + Sync + 'static {
    async fn lookup(&self, host: Option<HostId>, endpoint: &str) -> KResult<Vec<KnownHost>>;
    /// Every trusted key, also those without a `HostId` (quick connections, imported entries),
    /// for the "Known hosts" page. Sorted by `endpoint`, then `host` (entries without one first),
    /// then `key_type`.
    async fn list(&self) -> KResult<Vec<KnownHost>>;
    async fn save(&self, entry: KnownHost) -> KResult<()>;
    async fn remove(&self, host: Option<HostId>, endpoint: &str) -> KResult<()>;
}
