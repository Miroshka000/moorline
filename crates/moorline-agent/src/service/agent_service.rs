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
        self.list_hosts(cx, req).await
    }

    async fn host_status(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus> {
        AgentServiceImpl::host_status(self, cx, req).await
    }

    async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult> {
        AgentServiceImpl::exec(self, cx, req).await
    }

    async fn job_status(&self, cx: &CallContext, req: JobStatusReq) -> KResult<JobStatus> {
        AgentServiceImpl::job_status(self, cx, req).await
    }

    async fn job_cancel(&self, cx: &CallContext, req: JobReq) -> KResult<()> {
        AgentServiceImpl::job_cancel(self, cx, req).await
    }

    async fn fs_list(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult> {
        AgentServiceImpl::fs_list(self, cx, req).await
    }

    async fn fs_read(&self, cx: &CallContext, req: FsReadReq) -> KResult<FsReadResult> {
        AgentServiceImpl::fs_read(self, cx, req).await
    }

    async fn fs_write(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()> {
        AgentServiceImpl::fs_write(self, cx, req).await
    }

    async fn fs_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()> {
        AgentServiceImpl::fs_op(self, cx, req).await
    }

    async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId> {
        AgentServiceImpl::transfer(self, cx, req).await
    }

    async fn transfer_status(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress> {
        AgentServiceImpl::transfer_status(self, cx, req).await
    }

    async fn docker_ps(&self, cx: &CallContext, req: DockerPsReq) -> KResult<Vec<Container>> {
        AgentServiceImpl::docker_ps(self, cx, req).await
    }

    async fn docker_logs(&self, cx: &CallContext, req: DockerLogsReq) -> KResult<TextResult> {
        AgentServiceImpl::docker_logs(self, cx, req).await
    }

    async fn docker_container_action(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult> {
        AgentServiceImpl::docker_container_action(self, cx, req).await
    }

    async fn docker_images(&self, cx: &CallContext, req: HostReq) -> KResult<Vec<DockerImage>> {
        AgentServiceImpl::docker_images(self, cx, req).await
    }

    async fn docker_image_action(
        &self,
        cx: &CallContext,
        req: DockerImageReq,
    ) -> KResult<ExecResult> {
        AgentServiceImpl::docker_image_action(self, cx, req).await
    }

    async fn docker_compose(&self, cx: &CallContext, req: DockerComposeReq) -> KResult<ExecResult> {
        AgentServiceImpl::docker_compose(self, cx, req).await
    }

    async fn docker_image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId> {
        AgentServiceImpl::docker_image_transfer(self, cx, req).await
    }

    async fn service_status(&self, cx: &CallContext, req: ServiceReq) -> KResult<ServiceStatus> {
        AgentServiceImpl::service_status(self, cx, req).await
    }

    async fn service_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus> {
        AgentServiceImpl::service_action(self, cx, req).await
    }

    async fn logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult> {
        AgentServiceImpl::logs(self, cx, req).await
    }

    async fn forward_open(&self, cx: &CallContext, req: ForwardOpenReq) -> KResult<ForwardId> {
        AgentServiceImpl::forward_open(self, cx, req).await
    }

    async fn forward_list(
        &self,
        cx: &CallContext,
        req: ForwardListReq,
    ) -> KResult<Vec<ForwardInfo>> {
        AgentServiceImpl::forward_list(self, cx, req).await
    }

    async fn forward_close(&self, cx: &CallContext, req: ForwardCloseReq) -> KResult<()> {
        AgentServiceImpl::forward_close(self, cx, req).await
    }

    async fn audit_tail(&self, cx: &CallContext, req: AuditTailReq) -> KResult<Vec<AuditEntry>> {
        AgentServiceImpl::audit_tail(self, cx, req).await
    }
}
