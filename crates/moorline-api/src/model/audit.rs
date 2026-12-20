use crate::ids::HostId;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One append-only audit record. Written by `moorline-agent` for every agent tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AuditEntry {
    pub seq: u64,
    pub at: DateTime<Utc>,
    /// MCP client name as reported by the bridge (e.g. "claude-desktop").
    pub client: String,
    pub tool: String,
    pub host: Option<HostId>,
    /// Arguments with secrets/redacted fields removed.
    pub args_summary: String,
    pub outcome: AuditOutcome,
    /// SHA-256 chain: hash(prev_hash || this entry) — tamper evidence.
    pub chain_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuditOutcome {
    Ok,
    Error { message: String },
    DeniedByPolicy,
    DeniedByUser,
    ApprovedByUser,
}
