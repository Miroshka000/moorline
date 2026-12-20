//! Docker tools on each fake server's canned docker state.

use super::FakeAgentService;
use super::host_call::HostCall;
use crate::fixtures::DockerState;
use moorline_api::agent::{
    CallContext, ComposeAction, Container, ContainerAction, DockerComposeReq, DockerContainerReq,
    DockerImage, DockerImageReq, DockerLogsReq, DockerPsReq, ExecResult, HostReq, ImageAction,
    RemoteSubject, TextResult, ToolClass, ToolName,
};
use moorline_api::model::Host;
use moorline_api::ssh::ExecOutput;
use moorline_api::{KError, KResult};

/// Lines of canned log every fake container has.
const CONTAINER_LOG_LINES: u32 = 500;

impl FakeAgentService {
    fn docker<T>(&self, host: &Host, f: impl FnOnce(&mut DockerState) -> KResult<T>) -> KResult<T> {
        self.remote.with(host, |facts| match facts.docker.as_mut() {
            Some(docker) => f(docker),
            None => Err(super::docker_images::no_docker(host)),
        })
    }

    pub(super) async fn containers(
        &self,
        cx: &CallContext,
        req: DockerPsReq,
    ) -> KResult<Vec<Container>> {
        let call = HostCall::new(
            ToolName::DockerPs,
            &req.host,
            "",
            ToolClass::Read,
            RemoteSubject::Name(String::new()),
        );
        self.host_call(cx, call, |host| {
            self.docker(host, |d| {
                Ok(d.containers
                    .iter()
                    .filter(|c| req.all || c.state == "running")
                    .cloned()
                    .collect())
            })
        })
        .await
    }

    pub(super) async fn container_logs(
        &self,
        cx: &CallContext,
        req: DockerLogsReq,
    ) -> KResult<TextResult> {
        let name = req.container.as_str().to_owned();
        let call = HostCall::new(
            ToolName::DockerLogs,
            &req.host,
            &name,
            ToolClass::Read,
            RemoteSubject::Name(name.clone()),
        );
        self.host_call(cx, call, |host| {
            self.docker(host, |d| {
                find(&d.containers, &name)?;
                let lines = (1..=CONTAINER_LOG_LINES).map(|n| format!("{name} log line {n}"));
                Ok(super::system::tail_grep(
                    lines,
                    req.tail,
                    req.grep.as_deref(),
                ))
            })
        })
        .await
    }

    pub(super) async fn container_action(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult> {
        let name = req.container.as_str().to_owned();
        let args = format!("{:?} {name}", req.action).to_lowercase();
        let call = HostCall::new(
            ToolName::DockerContainerAction,
            &req.host,
            &args,
            req.action.class(),
            RemoteSubject::Name(name.clone()),
        );
        self.host_call(cx, call, |host| {
            self.docker(host, |d| {
                let index = find(&d.containers, &name)?;
                let (state, status) = match req.action {
                    ContainerAction::Remove => {
                        d.containers.remove(index);
                        return Ok(text(&name));
                    }
                    ContainerAction::Stop => ("exited", "Exited (0) 1 second ago"),
                    ContainerAction::Pause => ("paused", "Up 1 second (Paused)"),
                    ContainerAction::Start
                    | ContainerAction::Restart
                    | ContainerAction::Unpause => ("running", "Up 1 second"),
                };
                d.containers[index].state = state.to_owned();
                d.containers[index].status = status.to_owned();
                Ok(text(&name))
            })
        })
        .await
    }

    pub(super) async fn images(&self, cx: &CallContext, req: HostReq) -> KResult<Vec<DockerImage>> {
        let call = HostCall::new(
            ToolName::DockerImages,
            &req.host,
            "",
            ToolClass::Read,
            RemoteSubject::Name(String::new()),
        );
        self.host_call(cx, call, |host| self.docker(host, |d| Ok(d.images.clone())))
            .await
    }

    pub(super) async fn image_action(
        &self,
        cx: &CallContext,
        req: DockerImageReq,
    ) -> KResult<ExecResult> {
        let subject = match &req.action {
            ImageAction::Build { context_dir, .. } => {
                RemoteSubject::Path(context_dir.as_str().to_owned())
            }
            ImageAction::Pull { image }
            | ImageAction::Push { image }
            | ImageAction::Remove { image, .. } => RemoteSubject::Name(image.as_str().to_owned()),
            ImageAction::Tag { target, .. } => RemoteSubject::Name(target.as_str().to_owned()),
            ImageAction::Prune { .. } => RemoteSubject::Name(String::new()),
        };
        let args = format!("{:?}", req.action);
        let call = HostCall::new(
            ToolName::DockerImageAction,
            &req.host,
            &args,
            req.action.class(),
            subject,
        );
        self.host_call(cx, call, |host| {
            self.docker(host, |d| super::docker_images::apply(d, &req.action))
                .map(done)
        })
        .await
    }

    pub(super) async fn compose(
        &self,
        cx: &CallContext,
        req: DockerComposeReq,
    ) -> KResult<ExecResult> {
        let dir = req.project_dir.as_str().to_owned();
        let args = format!("{:?} {dir}", req.action).to_lowercase();
        let call = HostCall::new(
            ToolName::DockerCompose,
            &req.host,
            &args,
            req.action.class(),
            RemoteSubject::Path(dir.clone()),
        );
        self.host_call(cx, call, |host| {
            self.docker(host, |d| {
                let project = dir.rsplit('/').next().unwrap_or_default();
                let stdout = match req.action {
                    ComposeAction::Ps => d
                        .containers
                        .iter()
                        .filter(|c| c.compose_project.as_deref() == Some(project))
                        .map(|c| format!("{} {} {}\n", c.name, c.image, c.status))
                        .collect(),
                    action => format!("compose {action:?} in {dir}: done\n").to_lowercase(),
                };
                Ok(done(stdout))
            })
        })
        .await
    }
}

fn find(containers: &[Container], name: &str) -> KResult<usize> {
    containers
        .iter()
        .position(|c| c.name == name || c.id.starts_with(name))
        .ok_or_else(|| KError::NotFound(format!("container {name}")))
}

fn text(value: &str) -> TextResult {
    TextResult {
        text: value.to_owned(),
        truncated: false,
    }
}

pub(super) fn done(stdout: String) -> ExecResult {
    ExecResult::Done(ExecOutput {
        exit_code: Some(0),
        signal: None,
        stdout,
        stderr: String::new(),
        truncated: false,
        duration_ms: 0,
    })
}
