use crate::KResult;
use crate::model::AuditEntry;
use async_trait::async_trait;

/// Append-only, hash-chained audit log for agent actions.
#[async_trait]
pub trait AuditLog: Send + Sync + 'static {
    async fn append(&self, entry: AuditEntry) -> KResult<AuditEntry>;
    async fn tail(&self, limit: usize, before_seq: Option<u64>) -> KResult<Vec<AuditEntry>>;
    /// Recompute the chain; `Err` names the first broken seq.
    async fn verify(&self) -> KResult<()>;
}
