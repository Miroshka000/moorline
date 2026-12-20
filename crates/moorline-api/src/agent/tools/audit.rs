use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AuditTailReq {
    /// Default 50.
    pub limit: Option<u32>,
}
