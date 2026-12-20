use super::JobCommand;
use super::command::{exec_args, exec_command, exec_detail, invocation};
use crate::call::CallPlan;
use crate::policy::classify_exec;
use crate::service::AgentServiceImpl;
use moorline_api::agent::{
    CallContext, ExecReq, ExecResult, JobReq, JobStatus, JobStatusReq, MAX_COMMAND_BYTES,
    RemoteSubject, ToolName,
};
use moorline_api::model::Host;
use moorline_api::{KError, KResult};

impl AgentServiceImpl {
    /// `exec`: classed by the read-only allowlist and the danger patterns, decided by the
    /// policy, run as a job that answers at once when it ends within `background_after_secs`.
    pub(crate) async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult> {
        let tool = ToolName::Exec;
        let plan = CallPlan::new(tool, exec_args(&req)).with_detail(exec_detail(&req));
        let host = self
            .resolve_audited(cx, tool, &req.host, &plan.args)
            .await?;
        if req.command.trim().is_empty() || req.command.len() > MAX_COMMAND_BYTES {
            let error =
                KError::Invalid(format!("command must hold 1 to {MAX_COMMAND_BYTES} bytes"));
            return self.gate.fail(cx, &plan, error).await;
        }
        let class = classify_exec(&req.command, req.stdin.as_deref(), req.sudo);
        let subject = RemoteSubject::Command(req.command.clone());
        let mut plan = self
            .on_host(cx, plan, &host, class, subject, Vec::new())
            .await?;
        if let Some(whole) = invocation(&req) {
            let subject = RemoteSubject::Command(whole);
            plan = self
                .on_host(cx, plan, &host, class, subject, Vec::new())
                .await?;
        }
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = self.start_exec(cx, &host, req).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn start_exec(&self, cx: &CallContext, host: &Host, req: ExecReq) -> KResult<ExecResult> {
        let job = JobCommand {
            host: host.id,
            command: exec_command(&req.command, req.cwd.as_ref(), req.sudo)?,
            stdin: req.stdin,
            timeout_secs: req.timeout_secs,
            background_after_secs: req.background_after_secs,
        };
        self.start_job(cx, job).await
    }

    /// `job_status`: output of one of the caller's jobs from the given cursors.
    pub(crate) async fn job_status(
        &self,
        cx: &CallContext,
        req: JobStatusReq,
    ) -> KResult<JobStatus> {
        let plan = CallPlan::new(ToolName::JobStatus, req.job.to_string());
        let ticket = self.gate.pass(cx, &plan);
        let result = match self.hidden_hosts().await {
            Ok(hidden) => self.jobs.status(&cx.client, &req, &hidden),
            Err(error) => Err(error),
        };
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `job_cancel`: kills the remote processes of one of the caller's jobs.
    pub(crate) async fn job_cancel(&self, cx: &CallContext, req: JobReq) -> KResult<()> {
        let plan = CallPlan::new(ToolName::JobCancel, req.job.to_string());
        let ticket = self.gate.pass(cx, &plan);
        let result = match self.hidden_hosts().await {
            Ok(hidden) => self.jobs.cancel(&cx.client, req.job, &hidden),
            Err(error) => Err(error),
        };
        self.gate.finish(cx, &plan, ticket, result).await
    }
}
