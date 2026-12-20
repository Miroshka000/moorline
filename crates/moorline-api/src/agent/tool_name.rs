use crate::{KError, KResult};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Stable tool names. The MCP tool list is emitted in exactly this order (prompt-cache friendly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolName {
    HostsList,
    HostStatus,
    Exec,
    JobStatus,
    JobCancel,
    FsList,
    FsRead,
    FsWrite,
    FsOp,
    Transfer,
    TransferStatus,
    DockerPs,
    DockerLogs,
    DockerContainerAction,
    DockerImages,
    DockerImageAction,
    DockerCompose,
    DockerImageTransfer,
    ServiceStatus,
    ServiceAction,
    Logs,
    ForwardOpen,
    ForwardList,
    ForwardClose,
    AuditTail,
}

impl ToolName {
    /// Every tool, in MCP order.
    pub const ALL: [ToolName; 25] = [
        Self::HostsList,
        Self::HostStatus,
        Self::Exec,
        Self::JobStatus,
        Self::JobCancel,
        Self::FsList,
        Self::FsRead,
        Self::FsWrite,
        Self::FsOp,
        Self::Transfer,
        Self::TransferStatus,
        Self::DockerPs,
        Self::DockerLogs,
        Self::DockerContainerAction,
        Self::DockerImages,
        Self::DockerImageAction,
        Self::DockerCompose,
        Self::DockerImageTransfer,
        Self::ServiceStatus,
        Self::ServiceAction,
        Self::Logs,
        Self::ForwardOpen,
        Self::ForwardList,
        Self::ForwardClose,
        Self::AuditTail,
    ];

    /// The MCP tool name (same as the serde form).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HostsList => "hosts_list",
            Self::HostStatus => "host_status",
            Self::Exec => "exec",
            Self::JobStatus => "job_status",
            Self::JobCancel => "job_cancel",
            Self::FsList => "fs_list",
            Self::FsRead => "fs_read",
            Self::FsWrite => "fs_write",
            Self::FsOp => "fs_op",
            Self::Transfer => "transfer",
            Self::TransferStatus => "transfer_status",
            Self::DockerPs => "docker_ps",
            Self::DockerLogs => "docker_logs",
            Self::DockerContainerAction => "docker_container_action",
            Self::DockerImages => "docker_images",
            Self::DockerImageAction => "docker_image_action",
            Self::DockerCompose => "docker_compose",
            Self::DockerImageTransfer => "docker_image_transfer",
            Self::ServiceStatus => "service_status",
            Self::ServiceAction => "service_action",
            Self::Logs => "logs",
            Self::ForwardOpen => "forward_open",
            Self::ForwardList => "forward_list",
            Self::ForwardClose => "forward_close",
            Self::AuditTail => "audit_tail",
        }
    }
}

impl fmt::Display for ToolName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ToolName {
    type Err = KError;

    fn from_str(s: &str) -> KResult<Self> {
        Self::ALL
            .into_iter()
            .find(|tool| tool.as_str() == s)
            .ok_or_else(|| KError::Invalid(format!("unknown tool `{s}`")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_every_tool_once_with_its_serde_name() {
        let mut seen = std::collections::HashSet::new();
        for tool in ToolName::ALL {
            assert!(seen.insert(tool), "{tool} listed twice");
            let json = serde_json::to_value(tool).unwrap();
            assert_eq!(json, serde_json::Value::String(tool.as_str().to_owned()));
            assert_eq!(tool.as_str().parse::<ToolName>().unwrap(), tool);
        }
    }

    #[test]
    fn unknown_tool_name_is_invalid() {
        assert!(matches!(
            "rm_rf".parse::<ToolName>(),
            Err(KError::Invalid(_))
        ));
    }
}
