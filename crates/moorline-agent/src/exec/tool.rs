use super::JobCommand;
use super::command::{check_exec_input, exec_args, exec_command, exec_detail, invocation};
use crate::call::CallPlan;
use crate::policy::classify_exec;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, ExecReq, ExecResult, JobReq, JobStatus, JobStatusReq, RemoteSubject, ToolClass,
    ToolName,
};
use moorline_api::model::Host;

impl AgentServiceImpl {
    /// `exec`: classed by the read-only allowlist and the danger patterns, decided by the
    /// policy, run as a job that answers at once when it ends within `background_after_secs`.
    pub(crate) async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult> {
        let tool = ToolName::Exec;
        let plan = CallPlan::new(tool, exec_args(&req)).with_detail(exec_detail(&req));
        let host = self
            .resolve_audited(cx, tool, &req.host, &plan.args)
            .await?;
        if let Err(error) = check_exec_input(&req) {
            return self.gate.fail(cx, &plan, error.into()).await;
        }
        let plan = self.exec_parts(cx, plan, &host, &req).await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = self.start_exec(cx, &host, req).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// The policy parts of `exec`. With a working folder or stdin the whole invocation is what
    /// allow rules, grants and the mode decide on, so a grant for `make` in `/srv/www` never
    /// runs `make` elsewhere. Deny and ask rules written for the bare command still see it, in a
    /// part of class Read: the mode lets that part through, so it can only add a refusal or a
    /// question, and it offers no grant of its own.
    async fn exec_parts(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        req: &ExecReq,
    ) -> KResult<CallPlan> {
        let class = classify_exec(&req.command, req.stdin.as_deref(), req.sudo);
        let bare = RemoteSubject::Command(req.command.clone());
        let Some(whole) = invocation(req) else {
            return self.on_host(cx, plan, host, class, bare, Vec::new()).await;
        };
        let plan = self
            .on_host(cx, plan, host, ToolClass::Read, bare, Vec::new())
            .await?;
        let whole = RemoteSubject::Command(whole);
        self.on_host(cx, plan, host, class, whole, Vec::new()).await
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
