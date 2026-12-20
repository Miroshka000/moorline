use crate::ids::HostId;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One record as `moorline-agent` hands it to the log; the vault adds `seq` and `mac`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewAuditEntry {
    pub at: DateTime<Utc>,
    /// MCP client name as reported by the bridge (e.g. "claude-desktop"); `user` for changes the
    /// user made to agent permissions.
    pub client: String,
    /// Tool name, or `agent_settings` / `host_mode` for the user's permission changes.
    pub tool: String,
    /// Every host the call touched (both ends of a transfer).
    pub hosts: Vec<HostId>,
    /// Arguments with secrets redacted and file contents replaced by their size and hash.
    pub args_summary: String,
    pub outcome: AuditOutcome,
}

/// One append-only audit record. Written for every agent tool call, refusals included.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AuditEntry {
    pub seq: u64,
    #[serde(flatten)]
    pub record: NewAuditEntry,
    /// `HMAC-SHA256(key, prev_mac ‖ canonical JSON of this record)`, hex. The key is derived
    /// from the vault DEK, so editing or recomputing the chain needs the master password.
    pub mac: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuditOutcome {
    Ok,
    Error {
        message: String,
    },
    DeniedByPolicy,
    DeniedByUser,
    ApprovedByUser,
    /// Nobody answered the approval within `approval_timeout_secs`.
    ApprovalTimedOut,
    /// The MCP client cancelled the call.
    Cancelled,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_is_flat_json_and_round_trips() {
        let entry = AuditEntry {
            seq: 7,
            record: NewAuditEntry {
                at: Utc::now(),
                client: "claude-code".into(),
                tool: "exec".into(),
                hosts: vec![HostId::new()],
                args_summary: "uptime".into(),
                outcome: AuditOutcome::ApprovalTimedOut,
            },
            mac: "ab12".into(),
        };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["seq"], 7);
        assert_eq!(json["client"], "claude-code");
        assert_eq!(json["outcome"]["type"], "approval_timed_out");
        let back: AuditEntry = serde_json::from_value(json).unwrap();
        assert_eq!(back, entry);
    }
}
