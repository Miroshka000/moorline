use super::gate::{Gate, Pass};
use super::jobs::Jobs;
use super::plan::CallPlan;
use super::remote_state::RemoteState;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::agent::*;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardInfo, ForwardManager};
use moorline_api::ids::{ForwardId, JobId, TransferId};
use moorline_api::model::AuditEntry;
use moorline_api::sftp::{RemoteFsFactory, TransferEngine, TransferProgress};
use moorline_api::ssh::SessionManager;
use moorline_api::store::{AuditLog, HostStore};
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

/// What the fake agent works on, like `AgentDeps` of the real one.
pub struct FakeAgentDeps {
    pub hosts: Arc<dyn HostStore>,
    pub sessions: Arc<dyn SessionManager>,
    pub fs: Arc<dyn RemoteFsFactory>,
    pub transfers: Arc<dyn TransferEngine>,
    pub forwards: Arc<dyn ForwardManager>,
    pub audit: Arc<dyn AuditLog>,
    pub approver: Arc<dyn Approver>,
    pub events: broadcast::Sender<CoreEvent>,
}

/// See the module docs.
pub struct FakeAgentService {
    pub(super) gate: Gate,
    pub(super) remote: RemoteState,
    pub(super) jobs: Jobs,
}

impl FakeAgentService {
    pub fn new(deps: FakeAgentDeps) -> Self {
        Self {
            gate: Gate {
                deps,
                grants: Mutex::new(Vec::new()),
            },
            remote: RemoteState::default(),
            jobs: Jobs::default(),
        }
    }

    /// Audits a call that needs no policy decision (job and transfer lookups).
    async fn plain<T>(
        &self,
        cx: &CallContext,
        tool: ToolName,
        args: String,
        result: KResult<T>,
    ) -> KResult<T> {
        let plan = CallPlan::new(tool, args);
        self.gate.finish(cx, &plan, Pass::ByPolicy, result).await
    }
}

#[async_trait]
impl AgentService for FakeAgentService {
    async fn hosts_list(&self, cx: &CallContext, req: HostsListReq) -> KResult<Vec<HostSummary>> {
        let result = self.list_hosts(req).await;
        self.plain(cx, ToolName::HostsList, String::new(), result)
            .await
    }

    async fn host_status(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus> {
        self.status_of(cx, req).await
    }

    async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult> {
        self.run_exec(cx, req).await
    }

    async fn job_status(&self, cx: &CallContext, req: JobStatusReq) -> KResult<JobStatus> {
        let result = self.jobs.status(&cx.client, &req);
        self.plain(cx, ToolName::JobStatus, req.job.to_string(), result)
            .await
    }

    async fn job_cancel(&self, cx: &CallContext, req: JobReq) -> KResult<()> {
        let result = self.jobs.cancel(&cx.client, req.job);
        self.plain(cx, ToolName::JobCancel, req.job.to_string(), result)
            .await
    }

    async fn fs_list(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult> {
        self.list_dir(cx, req).await
    }

    async fn fs_read(&self, cx: &CallContext, req: FsReadReq) -> KResult<FsReadResult> {
        self.read_file(cx, req).await
    }

    async fn fs_write(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()> {
        self.write_file(cx, req).await
    }

    async fn fs_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()> {
        self.file_op(cx, req).await
    }

    async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId> {
        self.start_transfer(cx, req).await
    }

    async fn transfer_status(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress> {
        self.transfer_progress(cx, req).await
    }

    async fn docker_ps(&self, cx: &CallContext, req: DockerPsReq) -> KResult<Vec<Container>> {
        self.containers(cx, req).await
    }

    async fn docker_logs(&self, cx: &CallContext, req: DockerLogsReq) -> KResult<TextResult> {
        self.container_logs(cx, req).await
    }

    async fn docker_container_action(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult> {
        self.container_action(cx, req).await
    }

    async fn docker_images(&self, cx: &CallContext, req: HostReq) -> KResult<Vec<DockerImage>> {
        self.images(cx, req).await
    }

    async fn docker_image_action(
        &self,
        cx: &CallContext,
        req: DockerImageReq,
    ) -> KResult<ExecResult> {
        self.image_action(cx, req).await
    }

    async fn docker_compose(&self, cx: &CallContext, req: DockerComposeReq) -> KResult<ExecResult> {
        self.compose(cx, req).await
    }

    async fn docker_image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId> {
        self.image_transfer(cx, req).await
    }

    async fn service_status(&self, cx: &CallContext, req: ServiceReq) -> KResult<ServiceStatus> {
        self.unit_status(cx, req).await
    }

    async fn service_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus> {
        self.unit_action(cx, req).await
    }

    async fn logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult> {
        self.read_logs(cx, req).await
    }

    async fn forward_open(&self, cx: &CallContext, req: ForwardOpenReq) -> KResult<ForwardId> {
        self.open_forward(cx, req).await
    }

    async fn forward_list(
        &self,
        cx: &CallContext,
        _req: ForwardListReq,
    ) -> KResult<Vec<ForwardInfo>> {
        self.list_forwards(cx).await
    }

    async fn forward_close(&self, cx: &CallContext, req: ForwardCloseReq) -> KResult<()> {
        self.close_forward(cx, req).await
    }

    async fn audit_tail(&self, cx: &CallContext, req: AuditTailReq) -> KResult<Vec<AuditEntry>> {
        self.audit_entries(cx, req).await
    }
}
