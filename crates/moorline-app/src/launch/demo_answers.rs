use moorline_api::KResult;
use moorline_api::agent::{Container, DockerImage};
use moorline_api::shell::DockerName;
use moorline_testkit::fixtures::{Fixtures, remote_facts};
use moorline_testkit::{CannedOutput, FakeCore};
use moorline_ui_panels::LogSource;
use moorline_ui_panels::docker::command::{self, LOG_LINES};

/// Demo builds: what the fake servers answer to the Docker and log panels, so both can be seen
/// with something in them. Hosts with docker are those of the testkit's fixtures.
pub(super) fn seed_demo_answers(fake: &FakeCore) -> KResult<()> {
    if let Some(journal) = LogSource::Journal.command() {
        let lines = CannedOutput::stdout(demo_journal());
        fake.exec.set(None, &journal?, lines);
    }
    for host in Fixtures::demo().hosts {
        let Some(docker) = remote_facts(&host).docker else {
            continue;
        };
        let answer = |command: String, lines: Vec<String>| {
            let output = CannedOutput::stdout(lines.join("\n"));
            fake.exec.set(Some(host.id), &command, output);
        };
        let containers = docker.containers.iter().map(container_line).collect();
        answer(command::list_containers()?, containers);
        let images = docker.images.iter().map(image_line).collect();
        answer(command::list_images()?, images);
        for container in &docker.containers {
            let name = DockerName::new(container.name.clone())?;
            answer(command::logs(&name, LOG_LINES)?, container_log());
        }
    }
    Ok(())
}

/// A line of `docker ps --format '{{json .}}'`. The demo's texts are plain ASCII, which Rust
/// quotes the way JSON does.
fn container_line(container: &Container) -> String {
    let project = container.compose_project.as_deref().unwrap_or_default();
    let labels = format!("com.docker.compose.project={project}");
    format!(
        r#"{{"ID":{:?},"Names":{:?},"Image":{:?},"State":{:?},"Status":{:?},"Ports":{:?},"Labels":{labels:?}}}"#,
        container.id,
        container.name,
        container.image,
        container.state,
        container.status,
        container.ports,
    )
}

/// A line of `docker images --format '{{json .}}'`.
fn image_line(image: &DockerImage) -> String {
    format!(
        r#"{{"ID":{:?},"Repository":{:?},"Tag":{:?},"Size":{:?},"CreatedAt":{:?}}}"#,
        image.id, image.repository, image.tag, image.size, image.created,
    )
}

fn container_log() -> Vec<String> {
    (10..50)
        .map(|second| format!("2026-12-20T13:02:{second}Z GET /health 200 {second}ms"))
        .collect()
}

fn demo_journal() -> String {
    (10..50)
        .map(|second| {
            format!("2026-12-20T13:02:{second}+03:00 nginx[812]: reload {second} finished\n")
        })
        .collect()
}
