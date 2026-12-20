use super::AgentServiceImpl;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::agent::*;
use moorline_api::forward::ForwardInfo;
use moorline_api::ids::{ForwardId, JobId, TransferId};
use moorline_api::model::AuditEntry;
use moorline_api::sftp::TransferProgress;

/// Each tool lives in its feature module (`hosts`, `exec`, `files`, `transfer`, `docker`,
/// `system`, `forwards`); this only routes.
#[async_trait]
impl AgentService for AgentServiceImpl {
    async fn hosts_list(&self, cx: &CallContext, req: HostsListReq) -> KResult<Vec<HostSummary>> {
        self.audited(cx, ToolName::HostsList, self.list_hosts(cx, req))
            .await
    }

    async fn host_status(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus> {
        self.audited(
            cx,
            ToolName::HostStatus,
            AgentServiceImpl::host_status(self, cx, req),
        )
        .await
    }

    async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult> {
        self.audited(cx, ToolName::Exec, AgentServiceImpl::exec(self, cx, req))
            .await
    }

    async fn job_status(&self, cx: &CallContext, req: JobStatusReq) -> KResult<JobStatus> {
        self.audited(
            cx,
            ToolName::JobStatus,
            AgentServiceImpl::job_status(self, cx, req),
        )
        .await
    }

    async fn job_cancel(&self, cx: &CallContext, req: JobReq) -> KResult<()> {
        self.audited(
            cx,
            ToolName::JobCancel,
            AgentServiceImpl::job_cancel(self, cx, req),
        )
        .await
    }

    async fn fs_list(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult> {
        self.audited(
            cx,
            ToolName::FsList,
            AgentServiceImpl::fs_list(self, cx, req),
        )
        .await
    }

    async fn fs_read(&self, cx: &CallContext, req: FsReadReq) -> KResult<FsReadResult> {
        self.audited(
            cx,
            ToolName::FsRead,
            AgentServiceImpl::fs_read(self, cx, req),
        )
        .await
    }

    async fn fs_write(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()> {
        self.audited(
            cx,
            ToolName::FsWrite,
            AgentServiceImpl::fs_write(self, cx, req),
        )
        .await
    }

    async fn fs_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()> {
        self.audited(cx, ToolName::FsOp, AgentServiceImpl::fs_op(self, cx, req))
            .await
    }

    async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId> {
        self.audited(
            cx,
            ToolName::Transfer,
            AgentServiceImpl::transfer(self, cx, req),
        )
        .await
    }

    async fn transfer_status(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress> {
        self.audited(
            cx,
            ToolName::TransferStatus,
            AgentServiceImpl::transfer_status(self, cx, req),
        )
        .await
    }

    async fn docker_ps(&self, cx: &CallContext, req: DockerPsReq) -> KResult<Vec<Container>> {
        self.audited(
            cx,
            ToolName::DockerPs,
            AgentServiceImpl::docker_ps(self, cx, req),
        )
        .await
    }

    async fn docker_logs(&self, cx: &CallContext, req: DockerLogsReq) -> KResult<TextResult> {
        self.audited(
            cx,
            ToolName::DockerLogs,
            AgentServiceImpl::docker_logs(self, cx, req),
        )
        .await
    }

    async fn docker_container_action(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult> {
        self.audited(
            cx,
            ToolName::DockerContainerAction,
            AgentServiceImpl::docker_container_action(self, cx, req),
        )
        .await
    }

    async fn docker_images(&self, cx: &CallContext, req: HostReq) -> KResult<Vec<DockerImage>> {
        self.audited(
            cx,
            ToolName::DockerImages,
            AgentServiceImpl::docker_images(self, cx, req),
        )
        .await
    }

    async fn docker_image_action(
        &self,
        cx: &CallContext,
        req: DockerImageReq,
    ) -> KResult<ExecResult> {
        self.audited(
            cx,
            ToolName::DockerImageAction,
            AgentServiceImpl::docker_image_action(self, cx, req),
        )
        .await
    }

    async fn docker_compose(&self, cx: &CallContext, req: DockerComposeReq) -> KResult<ExecResult> {
        self.audited(
            cx,
            ToolName::DockerCompose,
            AgentServiceImpl::docker_compose(self, cx, req),
        )
        .await
    }

    async fn docker_image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId> {
        self.audited(
            cx,
            ToolName::DockerImageTransfer,
            AgentServiceImpl::docker_image_transfer(self, cx, req),
        )
        .await
    }

    async fn service_status(&self, cx: &CallContext, req: ServiceReq) -> KResult<ServiceStatus> {
        self.audited(
            cx,
            ToolName::ServiceStatus,
            AgentServiceImpl::service_status(self, cx, req),
        )
        .await
    }

    async fn service_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus> {
        self.audited(
            cx,
            ToolName::ServiceAction,
            AgentServiceImpl::service_action(self, cx, req),
        )
        .await
    }

    async fn logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult> {
        self.audited(cx, ToolName::Logs, AgentServiceImpl::logs(self, cx, req))
            .await
    }

    async fn forward_open(&self, cx: &CallContext, req: ForwardOpenReq) -> KResult<ForwardId> {
        self.audited(
            cx,
            ToolName::ForwardOpen,
            AgentServiceImpl::forward_open(self, cx, req),
        )
        .await
    }

    async fn forward_list(
        &self,
        cx: &CallContext,
        req: ForwardListReq,
    ) -> KResult<Vec<ForwardInfo>> {
        self.audited(
            cx,
            ToolName::ForwardList,
            AgentServiceImpl::forward_list(self, cx, req),
        )
        .await
    }

    async fn forward_close(&self, cx: &CallContext, req: ForwardCloseReq) -> KResult<()> {
        self.audited(
            cx,
            ToolName::ForwardClose,
            AgentServiceImpl::forward_close(self, cx, req),
        )
        .await
    }

    async fn audit_tail(&self, cx: &CallContext, req: AuditTailReq) -> KResult<Vec<AuditEntry>> {
        self.audited(
            cx,
            ToolName::AuditTail,
            AgentServiceImpl::audit_tail(self, cx, req),
        )
        .await
    }
}
