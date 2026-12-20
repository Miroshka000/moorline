//! The tool surface as a trait and the per-call context.

use super::tools::*;
use crate::KResult;
use crate::forward::ForwardInfo;
use crate::ids::*;
use crate::model::AuditEntry;
use crate::sftp::TransferProgress;
use async_trait::async_trait;

/// Context of one tool call (who is calling). Filled by the IPC server from the bridge handshake.
#[derive(Debug, Clone)]
pub struct CallContext {
    /// MCP `clientInfo.name` relayed by the bridge. Self-reported: informational, not an identity.
    pub client: String,
}

/// One method per [`ToolName`](crate::agent::ToolName). Implemented by `moorline-agent`.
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
