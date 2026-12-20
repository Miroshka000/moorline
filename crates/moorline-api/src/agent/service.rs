//! The tool surface as a trait, the stable tool names and the per-call context.

use super::tools::*;
use crate::forward::ForwardInfo;
use crate::ids::*;
use crate::model::AuditEntry;
use crate::sftp::TransferProgress;
use crate::{KError, KResult};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Context of one tool call (who is calling). Filled by the IPC server from the bridge handshake.
#[derive(Debug, Clone)]
pub struct CallContext {
    /// MCP `clientInfo.name` relayed by the bridge. Self-reported: informational, not an identity.
    pub client: String,
}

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

#[async_trait]
pub trait AgentService: Send + Sync + 'static {
    async fn hosts_list(&self, cx: &CallContext, req: HostsListReq) -> KResult<Vec<HostSummary>>;
    async fn host_status(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus>;

    async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult>;
    async fn job_status(&self, cx: &CallContext, req: JobStatusReq) -> KResult<JobStatus>;
    async fn job_cancel(&self, cx: &CallContext, req: JobReq) -> KResult<()>;

    async fn fs_list(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult>;
    async fn fs_read(&self, cx: &CallContext, req: FsReadReq) -> KResult<FsReadResult>;
    async fn fs_write(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()>;
    async fn fs_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()>;
    async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId>;
    async fn transfer_status(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress>;

    async fn docker_ps(&self, cx: &CallContext, req: DockerPsReq) -> KResult<Vec<Container>>;
    async fn docker_logs(&self, cx: &CallContext, req: DockerLogsReq) -> KResult<TextResult>;
    async fn docker_container_action(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult>;
    async fn docker_images(&self, cx: &CallContext, req: HostReq) -> KResult<Vec<DockerImage>>;
    async fn docker_image_action(
        &self,
        cx: &CallContext,
        req: DockerImageReq,
    ) -> KResult<ExecResult>;
    async fn docker_compose(&self, cx: &CallContext, req: DockerComposeReq) -> KResult<ExecResult>;
    async fn docker_image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId>;

    async fn service_status(&self, cx: &CallContext, req: ServiceReq) -> KResult<ServiceStatus>;
    async fn service_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus>;
    async fn logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult>;

    async fn forward_open(&self, cx: &CallContext, req: ForwardOpenReq) -> KResult<ForwardId>;
    async fn forward_list(
        &self,
        cx: &CallContext,
        req: ForwardListReq,
    ) -> KResult<Vec<ForwardInfo>>;
    async fn forward_close(&self, cx: &CallContext, req: ForwardCloseReq) -> KResult<()>;

    async fn audit_tail(&self, cx: &CallContext, req: AuditTailReq) -> KResult<Vec<AuditEntry>>;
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
