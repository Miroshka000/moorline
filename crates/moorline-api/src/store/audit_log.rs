use crate::KResult;
use crate::model::{AuditEntry, NewAuditEntry};
use async_trait::async_trait;

/// Result of re-checking the whole audit chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditVerification {
    Intact {
        entries: u64,
    },
    /// The record with this `seq` (or the link to it) was changed.
    BrokenAt {
        seq: u64,
    },
    /// Records after `found_last_seq` were deleted: the head kept in `meta` says `expected_last_seq`.
    Truncated {
        expected_last_seq: u64,
        found_last_seq: u64,
    },
}

/// Append-only audit log for agent actions, chained with HMAC-SHA256 on a key derived from the
/// vault DEK (`HKDF(DEK, "moorline-audit")`). The head of the chain (last `seq` and `mac`) is kept
/// in the encrypted `meta` table, so dropping records from the end is detected too.
#[async_trait]
pub trait AuditLog: Send + Sync + 'static {
    /// Assigns `seq` and `mac` inside one `BEGIN IMMEDIATE` transaction: the GUI and a headless
    /// instance may append at the same time.
    async fn append(&self, entry: NewAuditEntry) -> KResult<AuditEntry>;
    async fn tail(&self, limit: usize, before_seq: Option<u64>) -> KResult<Vec<AuditEntry>>;
    async fn verify(&self) -> KResult<AuditVerification>;
}
