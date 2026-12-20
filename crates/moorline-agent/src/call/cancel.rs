use moorline_api::model::NewAuditEntry;
use moorline_api::store::AuditLog;
use std::sync::Arc;

/// Writes a `Cancelled` audit record if the call is dropped before it ends: IPC `Cancel` drops
/// the call's future, and the log must show that the call was given up too.
pub struct CancelRecord {
    audit: Arc<dyn AuditLog>,
    record: Option<NewAuditEntry>,
}

impl CancelRecord {
    pub fn new(audit: Arc<dyn AuditLog>, record: NewAuditEntry) -> Self {
        Self {
            audit,
            record: Some(record),
        }
    }

    /// The call ended on its own: nothing to write on drop.
    pub fn disarm(&mut self) {
        self.record = None;
    }
}

impl Drop for CancelRecord {
    fn drop(&mut self) {
        let Some(record) = self.record.take() else {
            return;
        };
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            tracing::warn!(tool = %record.tool, "cancelled agent call not audited: no runtime");
            return;
        };
        let audit = Arc::clone(&self.audit);
        runtime.spawn(async move {
            if let Err(error) = audit.append(record).await {
                tracing::warn!(%error, "cancelled agent call not audited");
            }
        });
    }
}
