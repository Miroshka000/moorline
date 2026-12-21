//! Image actions on a fake docker state, and `docker_image_transfer`.

use super::FakeAgentService;
use super::plan::CallPlan;
use crate::fixtures::DockerState;
use moorline_api::agent::{
    CallContext, DockerImage, DockerImageTransferReq, ImageAction, RemoteSubject, ToolClass,
    ToolName,
};
use moorline_api::ids::JobId;
use moorline_api::model::Host;
use moorline_api::ssh::ExecOutput;
use moorline_api::{KError, KResult};
use sha2::{Digest, Sha256};

pub(super) fn no_docker(host: &Host) -> KError {
    KError::Remote(format!("docker is not installed on {}", host.label))
}

/// `repo:tag` of an image reference (`latest` when no tag is given).
fn split_ref(image: &str) -> (String, String) {
    let name = image.split('@').next().unwrap_or(image);
    let slash = name.rfind('/').map_or(0, |i| i + 1);
    match name[slash..].rfind(':') {
        Some(colon) => (
            name[..slash + colon].to_owned(),
            name[slash + colon + 1..].to_owned(),
        ),
        None => (name.to_owned(), "latest".to_owned()),
    }
}

fn position(images: &[DockerImage], image: &str) -> Option<usize> {
    let (repository, tag) = split_ref(image);
    images
        .iter()
        .position(|i| (i.repository == repository && i.tag == tag) || i.id == image)
}

fn image_entry(image: &str, size: &str) -> DockerImage {
    let (repository, tag) = split_ref(image);
    DockerImage {
        id: format!(
            "sha256:{}",
            &hex::encode(Sha256::digest(image.as_bytes()))[..12]
        ),
        repository,
        tag,
        size: size.to_owned(),
        created: "2026-12-20 10:00:00 +0000 UTC".to_owned(),
    }
}

fn find(docker: &DockerState, image: &str) -> KResult<usize> {
    position(&docker.images, image).ok_or_else(|| KError::NotFound(format!("image {image}")))
}

fn reference(image: &DockerImage) -> String {
    format!("{}:{}", image.repository, image.tag)
}

/// Applies an image action; returns what the docker CLI would print.
pub(super) fn apply(docker: &mut DockerState, action: &ImageAction) -> KResult<String> {
    match action {
        ImageAction::Pull { image } | ImageAction::Build { tag: image, .. } => {
            if position(&docker.images, image.as_str()).is_none() {
                docker.images.push(image_entry(image.as_str(), "48MB"));
            }
            Ok(format!("{image}: done\n"))
        }
        ImageAction::Push { image } => {
            find(docker, image.as_str())?;
            Ok(format!("{image}: pushed\n"))
        }
        ImageAction::Tag { source, target } => {
            let mut tagged = docker.images[find(docker, source.as_str())?].clone();
            (tagged.repository, tagged.tag) = split_ref(target.as_str());
            docker.images.push(tagged);
            Ok(String::new())
        }
        ImageAction::Remove { image, force } => remove(docker, image.as_str(), *force),
        ImageAction::Prune { all } => Ok(prune(docker, *all)),
    }
}

fn remove(docker: &mut DockerState, image: &str, force: bool) -> KResult<String> {
    let index = find(docker, image)?;
    let used = reference(&docker.images[index]);
    if !force && docker.containers.iter().any(|c| c.image == used) {
        return Err(KError::Conflict(format!(
            "image {image} is used by a container"
        )));
    }
    docker.images.remove(index);
    Ok(format!("Untagged: {image}\n"))
}

/// The fake has no dangling images: only `all` removes something (images no container uses).
fn prune(docker: &mut DockerState, all: bool) -> String {
    let before = docker.images.len();
    if all {
        let used: Vec<String> = docker.containers.iter().map(|c| c.image.clone()).collect();
        docker.images.retain(|i| used.contains(&reference(i)));
    }
    format!("Deleted Images: {}\n", before - docker.images.len())
}

impl FakeAgentService {
    pub(super) async fn image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId> {
        let image = req.image.as_str().to_owned();
        let args = format!("{image}: {} -> {}", req.from, req.to);
        let tool = ToolName::DockerImageTransfer;
        let from = self.resolve_audited(cx, tool, &req.from, &args).await?;
        let to = self.resolve_audited(cx, tool, &req.to, &args).await?;
        let plan = CallPlan::new(tool, &args);
        let plan = self
            .on_host(
                cx,
                plan,
                &from,
                ToolClass::Read,
                RemoteSubject::Name(image.clone()),
            )
            .await?;
        let plan = self
            .on_host(
                cx,
                plan,
                &to,
                ToolClass::Write,
                RemoteSubject::Name(image.clone()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let copied = self.copy_image(&from, &to, &image);
        let result = copied.map(|loaded| {
            let output = ExecOutput {
                exit_code: Some(0),
                signal: None,
                stdout: format!("Loaded image: {loaded}\n"),
                stderr: String::new(),
                truncated: false,
                duration_ms: 0,
            };
            let events = self.gate.deps.events.clone();
            self.jobs
                .spawn(&cx.client, events, async move { Ok(output) })
                .0
        });
        self.gate.finish(cx, &plan, pass, result).await
    }

    fn copy_image(&self, from: &Host, to: &Host, image: &str) -> KResult<String> {
        let entry = self.remote.with(from, |facts| {
            let docker = facts.docker.as_ref().ok_or_else(|| no_docker(from))?;
            let index = position(&docker.images, image)
                .ok_or_else(|| KError::NotFound(format!("image {image}")))?;
            Ok::<_, KError>(docker.images[index].clone())
        })?;
        self.remote.with(to, |facts| {
            let docker = facts.docker.as_mut().ok_or_else(|| no_docker(to))?;
            if position(&docker.images, image).is_none() {
                docker.images.push(entry.clone());
            }
            Ok::<_, KError>(())
        })?;
        Ok(format!("{}:{}", entry.repository, entry.tag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_references_split_into_repository_and_tag() {
        assert_eq!(split_ref("nginx"), ("nginx".into(), "latest".into()));
        assert_eq!(
            split_ref("ghcr.io/acme/shop:1.4.2"),
            ("ghcr.io/acme/shop".into(), "1.4.2".into())
        );
        assert_eq!(
            split_ref("localhost:5000/app"),
            ("localhost:5000/app".into(), "latest".into())
        );
    }
}
