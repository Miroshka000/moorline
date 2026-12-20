use super::HostRef;
use crate::ids::TransferId;
use crate::sftp::ConflictPolicy;
use crate::shell::RemotePath;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// `Local` paths are on the machine running moorline (the user's PC): they follow the user's
/// local access mode, sensitive paths always ask, and Moorline's own secrets are refused.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEndpoint {
    Local { path: String },
    Remote { host: HostRef, path: RemotePath },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TransferReq {
    pub source: AgentEndpoint,
    pub destination: AgentEndpoint,
    #[serde(default)]
    pub recursive: bool,
    /// Default `fail`.
    #[serde(default)]
    pub on_conflict: ConflictPolicy,
    #[serde(default)]
    pub verify: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TransferStatusReq {
    pub transfer: TransferId,
}
