use crate::call::CallPlan;
use crate::exec::{JobCommand, in_dir};
use crate::files::{PathCall, PathPart};
use crate::remote::LastLink;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, ComposeAction, DEFAULT_BACKGROUND_AFTER_SECS, DEFAULT_LOG_LINES, DockerComposeReq,
    ExecResult, ToolName,
};
use moorline_api::shell::DockerName;

/// How long a compose action may run (pulls and starts can be slow).
const COMPOSE_TIMEOUT_SECS: u64 = 1800;

impl AgentServiceImpl {
    /// `docker_compose`: one action in a project folder, checked against its real path and run
    /// there as a job. `up` starts detached, `logs` never follows.
    pub(crate) async fn docker_compose(
        &self,
        cx: &CallContext,
        req: DockerComposeReq,
    ) -> KResult<ExecResult> {
        let tool = ToolName::DockerCompose;
        let dir = req.project_dir.as_str();
        let words = compose_words(&req.action, &req.services);
        let args = format!("{} (in {dir})", words.join(" "));
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let plan = CallPlan::new(tool, args);
        let part = PathPart {
            path: dir,
            last: LastLink::Follow,
            class: req.action.class(),
        };
        let PathCall {
            plan, ticket, real, ..
        } = self.authorize_path(cx, plan, &host, part).await?;
        let result = async {
            let job = JobCommand {
                host: host.id,
                command: in_dir(&real, &words)?,
                stdin: None,
                timeout_secs: COMPOSE_TIMEOUT_SECS,
                background_after_secs: DEFAULT_BACKGROUND_AFTER_SECS,
            };
            self.start_job(cx, job).await
        }
        .await;
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

fn compose_words(action: &ComposeAction, services: &[DockerName]) -> Vec<String> {
    let tail = DEFAULT_LOG_LINES.to_string();
    let action: &[&str] = match action {
        ComposeAction::Up => &["up", "--detach"],
        ComposeAction::Down => &["down"],
        ComposeAction::Ps => &["ps"],
        ComposeAction::Logs => &["logs", "--no-color", "--tail", &tail],
        ComposeAction::Pull => &["pull"],
        ComposeAction::Restart => &["restart"],
        ComposeAction::Config => &["config"],
    };
    let mut words: Vec<String> = ["docker", "compose"]
        .iter()
        .chain(action)
        .map(|w| (*w).to_owned())
        .collect();
    if !services.is_empty() {
        words.push("--".to_owned());
        words.extend(services.iter().map(ToString::to_string));
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn services_come_after_the_options() {
        let web = DockerName::new("web").unwrap();
        assert_eq!(
            compose_words(&ComposeAction::Up, &[web]),
            ["docker", "compose", "up", "--detach", "--", "web"]
        );
        assert_eq!(
            compose_words(&ComposeAction::Logs, &[]),
            ["docker", "compose", "logs", "--no-color", "--tail", "200"]
        );
    }
}
