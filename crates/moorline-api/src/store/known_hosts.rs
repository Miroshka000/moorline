use crate::KResult;
use crate::ids::HostId;
use crate::model::KnownHost;
use async_trait::async_trait;

/// Trusted host keys: by `HostId` for saved hosts, by endpoint for the rest (see [`KnownHost`]).
#[async_trait]
pub trait KnownHosts: Send + Sync + 'static {
    async fn lookup(&self, host: Option<HostId>, endpoint: &str) -> KResult<Vec<KnownHost>>;
    async fn save(&self, entry: KnownHost) -> KResult<()>;
    async fn remove(&self, host: Option<HostId>, endpoint: &str) -> KResult<()>;
}
