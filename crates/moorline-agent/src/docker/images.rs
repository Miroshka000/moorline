use super::image_words::{BuildPaths, image_subject, image_words};
use super::parse::{JSON_LINES, images};
use crate::call::{CallPlan, Ticket};
use crate::exec::JobCommand;
use crate::files::PathPart;
use crate::remote::LastLink;
use crate::service::{AgentServiceImpl, SHORT_OUTPUT_BYTES, succeeded};
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, DEFAULT_BACKGROUND_AFTER_SECS, DockerImage, DockerImageReq, ExecResult, HostReq,
    ImageAction, MAX_LIST_LIMIT, RemoteSubject, ToolClass, ToolName,
};
use moorline_api::model::Host;
use moorline_api::shell::command_line;

/// How long a pull, push or build may run.
pub const IMAGE_TIMEOUT_SECS: u64 = 3600;

impl AgentServiceImpl {
    /// `docker_images`: images from `docker images --format '{{json .}}'`.
    pub(crate) async fn docker_images(
        &self,
        cx: &CallContext,
        req: HostReq,
    ) -> KResult<Vec<DockerImage>> {
        let tool = ToolName::DockerImages;
        let host = self.resolve_audited(cx, tool, &req.host, "").await?;
        let plan = CallPlan::new(tool, "");
        let subject = RemoteSubject::Name(String::new());
        let plan = self
            .on_host(cx, plan, &host, ToolClass::Read, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let words = ["docker", "images", "--format", JSON_LINES];
        let result = self
            .run_words(cx, host.id, &words, None, SHORT_OUTPUT_BYTES)
            .await
            .and_then(|output| succeeded(output, "docker"))
            .map(|output| {
                let mut found = images(&output.stdout);
                found.truncate(MAX_LIST_LIMIT as usize);
                found
            });
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `docker_image_action`: pull, push, remove, tag, build or prune, run as a job. A build is
    /// checked against the real paths of its context folder and Dockerfile, and runs on them.
    pub(crate) async fn docker_image_action(
        &self,
        cx: &CallContext,
        req: DockerImageReq,
    ) -> KResult<ExecResult> {
        let tool = ToolName::DockerImageAction;
        let args = image_words(&req.action, None).join(" ");
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let plan = CallPlan::new(tool, args);
        let (plan, ticket, build) = self
            .authorize_image_action(cx, plan, &host, &req.action)
            .await?;
        let result = async {
            let job = JobCommand {
                host: host.id,
                command: command_line(image_words(&req.action, build.as_ref()))?,
                stdin: None,
                timeout_secs: IMAGE_TIMEOUT_SECS,
                background_after_secs: DEFAULT_BACKGROUND_AFTER_SECS,
            };
            self.start_job(cx, job).await
        }
        .await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// The decision on an image action; a build also returns the real paths it checked.
    async fn authorize_image_action(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        action: &ImageAction,
    ) -> KResult<(CallPlan, Ticket, Option<BuildPaths>)> {
        let class = action.class();
        if let ImageAction::Build {
            context_dir,
            dockerfile,
            ..
        } = action
        {
            let build = BuildPaths {
                context: context_dir.to_string(),
                dockerfile: dockerfile.as_ref().map(ToString::to_string),
            };
            let (plan, real) = self.build_plan(cx, plan, host, &build, class).await?;
            let ticket = self.gate.authorize(cx, &plan).await?;
            return Ok((plan, ticket, Some(real)));
        }
        let subject = RemoteSubject::Name(image_subject(action));
        let plan = self
            .on_host(cx, plan, host, class, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        Ok((plan, ticket, None))
    }

    /// The context folder and the Dockerfile of a build in the plan; returns their real paths.
    async fn build_plan(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        build: &BuildPaths,
        class: ToolClass,
    ) -> KResult<(CallPlan, BuildPaths)> {
        let written: Vec<(&str, ToolClass)> = std::iter::once(build.context.as_str())
            .chain(build.dockerfile.as_deref())
            .map(|path| (path, class))
            .collect();
        self.precheck_paths(cx, &plan, host, &written).await?;
        let connected = self.connect_fs(cx, &plan, host).await?;
        let fs = connected.fs.as_ref();
        let part = |path| PathPart {
            path,
            last: LastLink::Follow,
            class,
        };
        let (mut plan, context) = self
            .add_path(cx, plan, host, fs, part(build.context.as_str()))
            .await?;
        let mut dockerfile = None;
        if let Some(file) = &build.dockerfile {
            let (with_file, real) = self.add_path(cx, plan, host, fs, part(file)).await?;
            plan = with_file;
            dockerfile = Some(real);
        }
        Ok((
            plan,
            BuildPaths {
                context,
                dockerfile,
            },
        ))
    }
}
