use super::MAX_LIST_LIMIT;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AuditTailReq {
    /// Entries to return, newest first.
    #[serde(default = "super::limits::default_audit_tail_limit")]
    #[schemars(range(min = 1, max = MAX_LIST_LIMIT))]
    pub limit: u32,
}
