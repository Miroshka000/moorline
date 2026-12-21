//! Canned `docker` answers for the fake core: what the docker panel's commands print on the fake
//! hosts that have docker (`web-1`, `staging` in the testkit's fixtures). Used by the gallery
//! and the integration tests; the fake exec table matches command lines exactly.

use moorline_api::agent::{Container, ContainerAction, DockerImage};
use moorline_api::model::Host;
use moorline_api::shell::{DockerName, ImageRef};
use moorline_testkit::fixtures::remote_facts;
use moorline_testkit::{CannedOutput, FakeCore};
use moorline_ui_panels::docker::command::{self, LOG_LINES};
use serde_json::json;

/// Teaches every fake host with docker the panel's commands; returns how many hosts that was.
pub fn seed(fake: &FakeCore, hosts: &[Host]) -> moorline_api::KResult<usize> {
    let mut seeded = 0;
    for host in hosts {
        let Some(docker) = remote_facts(host).docker else {
            continue;
        };
        let answer =
            |command: String, output: CannedOutput| fake.exec.set(Some(host.id), &command, output);
        let ps: Vec<String> = docker.containers.iter().map(ps_line).collect();
        answer(
            command::list_containers()?,
            CannedOutput::stdout(ps.join("\n")),
        );
        let images: Vec<String> = docker.images.iter().map(image_line).collect();
        answer(
            command::list_images()?,
            CannedOutput::stdout(images.join("\n")),
        );
        for container in &docker.containers {
            let name = DockerName::new(container.name.clone())?;
            answer(
                command::logs(&name, LOG_LINES)?,
                CannedOutput::stdout(logs(container)),
            );
            for action in [
                ContainerAction::Start,
                ContainerAction::Stop,
                ContainerAction::Restart,
                ContainerAction::Pause,
                ContainerAction::Unpause,
                ContainerAction::Remove,
            ] {
                answer(
                    command::container_action(&action, &name)?,
                    CannedOutput::stdout(format!("{}\n", container.name)),
                );
            }
        }
        for image in &docker.images {
            let reference = ImageRef::new(format!("{}:{}", image.repository, image.tag))?;
            answer(
                command::remove_image(&reference)?,
                CannedOutput::stdout(format!("Untagged: {reference}\n")),
            );
        }
        seeded += 1;
    }
    Ok(seeded)
}

/// One line of `docker ps --all --format '{{json .}}'`.
fn ps_line(container: &Container) -> String {
    let labels = container
        .compose_project
        .as_ref()
        .map(|project| format!("com.docker.compose.project={project}"))
        .unwrap_or_default();
    json!({
        "ID": container.id,
        "Names": container.name,
        "Image": container.image,
        "State": container.state,
        "Status": container.status,
        "Ports": container.ports,
        "Labels": labels,
    })
    .to_string()
}

/// One line of `docker images --format '{{json .}}'`.
fn image_line(image: &DockerImage) -> String {
    json!({
        "ID": image.id,
        "Repository": image.repository,
        "Tag": image.tag,
        "Size": image.size,
        "CreatedAt": image.created,
    })
    .to_string()
}

fn logs(container: &Container) -> String {
    (1..=20)
        .map(|n| {
            format!(
                "2026-12-20T09:{n:02}:00Z {} request {n} handled\n",
                container.name
            )
        })
        .collect()
}
