use super::images::IMAGE_TIMEOUT_SECS;
use crate::call::CallPlan;
use crate::jobs::drive_pipe;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, DockerImageTransferReq, RemoteSubject, ToolClass, ToolName,
};
use moorline_api::ids::JobId;
use moorline_api::model::Host;
use moorline_api::shell::command_line;
use std::time::Duration;

impl AgentServiceImpl {
    /// `docker_image_transfer`: `docker save` on one host piped into `docker load` on another
    /// through this machine, as a job. The source reads, the destination writes.
    pub(crate) async fn docker_image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId> {
        let tool = ToolName::DockerImageTransfer;
        let image = req.image.as_str();
        let args = format!("{image}: {} -> {}", req.from, req.to);
        let from = self.resolve_audited(cx, tool, &req.from, &args).await?;
        let to = self.resolve_audited(cx, tool, &req.to, &args).await?;
        let plan = CallPlan::new(tool, &args).with_detail(format!(
            "docker save {image} on {} | docker load on {}",
            from.label, to.label
        ));
        let subject = || RemoteSubject::Name(image.to_owned());
        let plan = self
            .on_host(cx, plan, &from, ToolClass::Read, subject(), Vec::new())
            .await?;
        let plan = self
            .on_host(cx, plan, &to, ToolClass::Write, subject(), Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = self.pipe_image(cx, &from, &to, image).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn pipe_image(
        &self,
        cx: &CallContext,
        from: &Host,
        to: &Host,
        image: &str,
    ) -> KResult<JobId> {
        let from_lease = self.session(cx, from.id).await?;
        let to_lease = self.session(cx, to.id).await?;
        let save = command_line(["docker", "save", "--", image])?;
        let load = command_line(["docker", "load"])?;
        let source = self
            .sessions
            .exec_stream(from_lease.id, save, false)
            .await?;
        let sink = match self.sessions.exec_stream(to_lease.id, load, false).await {
            Ok(sink) => sink,
            Err(error) => {
                if let Err(kill_error) = source.process.kill().await {
                    tracing::warn!(%kill_error, "docker save was not killed");
                }
                return Err(error);
            }
        };
        let timeout = Duration::from_secs(IMAGE_TIMEOUT_SECS);
        let (job, _done) = self.jobs.spawn(
            &cx.client,
            vec![from.id, to.id],
            move |state, cancel| async move {
                let _sessions = (from_lease, to_lease);
                drive_pipe(source, sink, timeout, cancel, state).await
            },
        )?;
        Ok(job)
    }
}
