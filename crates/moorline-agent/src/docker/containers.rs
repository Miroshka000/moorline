use super::parse::{JSON_LINES, containers};
use crate::call::CallPlan;
use crate::output::{DEFAULT_LOG_SCAN_LINES, grep_tail, redacted};
use crate::service::{AgentServiceImpl, SHORT_OUTPUT_BYTES, merged, succeeded};
use crate::system::docker_since;
use chrono::Utc;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, Container, ContainerAction, DockerContainerReq, DockerLogsReq, DockerPsReq,
    MAX_LIST_LIMIT, RemoteSubject, TextResult, ToolClass, ToolName,
};

/// Output kept from `docker logs` before the tail and grep are applied here.
const LOG_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

impl AgentServiceImpl {
    /// `docker_ps`: containers from `docker ps --format '{{json .}}'`.
    pub(crate) async fn docker_ps(
        &self,
        cx: &CallContext,
        req: DockerPsReq,
    ) -> KResult<Vec<Container>> {
        let tool = ToolName::DockerPs;
        let args = if req.all { "--all" } else { "" };
        let host = self.resolve_audited(cx, tool, &req.host, args).await?;
        let plan = CallPlan::new(tool, args);
        let subject = RemoteSubject::Name(String::new());
        let plan = self
            .on_host(cx, plan, &host, ToolClass::Read, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let mut words = vec!["docker", "ps", "--format", JSON_LINES];
        if req.all {
            words.push("--all");
        }
        let result = self
            .run_words(cx, host.id, &words, None, SHORT_OUTPUT_BYTES)
            .await
            .and_then(|output| succeeded(output, "docker"))
            .map(|output| {
                let mut found = containers(&output.stdout);
                found.truncate(MAX_LIST_LIMIT as usize);
                found
            });
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `docker_logs`: the last `tail` lines (with `grep`, the last matching ones) of a container,
    /// stdout and stderr in order.
    pub(crate) async fn docker_logs(
        &self,
        cx: &CallContext,
        req: DockerLogsReq,
    ) -> KResult<TextResult> {
        let tool = ToolName::DockerLogs;
        let name = req.container.as_str();
        let host = self.resolve_audited(cx, tool, &req.host, name).await?;
        let plan = CallPlan::new(tool, name);
        let subject = RemoteSubject::Name(name.to_owned());
        let plan = self
            .on_host(cx, plan, &host, ToolClass::Read, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let scan = if req.grep.is_some() {
            DEFAULT_LOG_SCAN_LINES.max(req.tail)
        } else {
            req.tail
        };
        let mut words = vec![
            "docker".to_owned(),
            "logs".into(),
            "--tail".into(),
            scan.to_string(),
        ];
        if let Some(since) = req.since.as_ref().and_then(|s| docker_since(s, Utc::now())) {
            words.extend(["--since".to_owned(), since]);
        }
        words.extend(["--".to_owned(), name.to_owned()]);
        let result = self
            .run_words(cx, host.id, &merged(&words), None, LOG_OUTPUT_BYTES)
            .await
            .and_then(|output| succeeded(output, "docker logs"))
            .map(|output| {
                grep_tail(
                    &output.stdout,
                    req.tail,
                    req.grep.as_deref(),
                    output.truncated,
                )
            });
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `docker_container_action`: start, stop, restart, pause, unpause or remove a container.
    pub(crate) async fn docker_container_action(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult> {
        let tool = ToolName::DockerContainerAction;
        let name = req.container.as_str();
        let verb = container_verb(&req.action);
        let args = format!("docker {verb} {name}");
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let plan = CallPlan::new(tool, args);
        let subject = RemoteSubject::Name(name.to_owned());
        let plan = self
            .on_host(cx, plan, &host, req.action.class(), subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let words = merged(&["docker", verb, "--", name]);
        let result = self
            .run_words(cx, host.id, &words, None, SHORT_OUTPUT_BYTES)
            .await
            .and_then(|output| succeeded(output, &format!("docker {verb}")))
            .map(|output| TextResult {
                text: redacted(output.stdout.trim()),
                truncated: output.truncated,
            });
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

fn container_verb(action: &ContainerAction) -> &'static str {
    match action {
        ContainerAction::Start => "start",
        ContainerAction::Stop => "stop",
        ContainerAction::Restart => "restart",
        ContainerAction::Pause => "pause",
        ContainerAction::Unpause => "unpause",
        ContainerAction::Remove => "rm",
    }
}
