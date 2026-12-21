//! `docker ps` and `docker images` with `--format '{{json .}}'`: one JSON object per line.

use moorline_api::agent::{Container, DockerImage};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// The format argument that makes docker print one JSON object per line.
pub const JSON_LINES: &str = "{{json .}}";
/// Label docker compose puts on its containers.
const COMPOSE_PROJECT_LABEL: &str = "com.docker.compose.project";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PsLine {
    #[serde(rename = "ID")]
    id: String,
    names: String,
    image: String,
    #[serde(default)]
    state: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    ports: String,
    #[serde(default)]
    labels: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ImageLine {
    #[serde(rename = "ID")]
    id: String,
    repository: String,
    tag: String,
    #[serde(default)]
    size: String,
    #[serde(default)]
    created_at: String,
}

pub fn containers(output: &str) -> Vec<Container> {
    json_lines::<PsLine>(output)
        .map(|line| Container {
            state: if line.state.is_empty() {
                state_from_status(&line.status).to_owned()
            } else {
                line.state
            },
            compose_project: label(&line.labels, COMPOSE_PROJECT_LABEL),
            id: line.id,
            name: line.names,
            image: line.image,
            status: line.status,
            ports: line.ports,
        })
        .collect()
}

pub fn images(output: &str) -> Vec<DockerImage> {
    json_lines::<ImageLine>(output)
        .map(|line| DockerImage {
            id: line.id,
            repository: line.repository,
            tag: line.tag,
            size: line.size,
            created: line.created_at,
        })
        .collect()
}

/// Lines that are not such an object (a warning, an old docker) are skipped.
fn json_lines<T: DeserializeOwned>(output: &str) -> impl Iterator<Item = T> + '_ {
    output.lines().filter_map(|line| {
        let line = line.trim();
        if !line.starts_with('{') {
            return None;
        }
        serde_json::from_str(line)
            .map_err(|error| tracing::debug!(%error, "docker printed a line we do not read"))
            .ok()
    })
}

/// `k=v,k=v` labels: the value of `key`.
fn label(labels: &str, key: &str) -> Option<String> {
    labels
        .split(',')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.to_owned())
}

/// Docker before 20.10 has no `State` in `ps`: it is read from `Status`.
fn state_from_status(status: &str) -> &'static str {
    if status.starts_with("Up") {
        if status.contains("(Paused)") {
            "paused"
        } else {
            "running"
        }
    } else if status.starts_with("Exited") {
        "exited"
    } else if status.starts_with("Restarting") {
        "restarting"
    } else if status.starts_with("Created") {
        "created"
    } else {
        "dead"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ps_lines_become_containers() {
        let output = r#"{"Command":"\"sh -c\"","ID":"3f2a9c01b7d4","Image":"testenv/busybox:1","Labels":"com.docker.compose.project=demo,com.docker.compose.service=web","Names":"demo-web-1","Ports":"","State":"running","Status":"Up 3 minutes"}
WARNING: something
{"ID":"a91b","Image":"x","Names":"old","Status":"Exited (0) 2 days ago"}"#;
        let found = containers(output);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "demo-web-1");
        assert_eq!(found[0].compose_project.as_deref(), Some("demo"));
        assert_eq!(found[1].state, "exited");
        assert_eq!(found[1].compose_project, None);
    }

    #[test]
    fn image_lines_become_images() {
        let output = r#"{"Containers":"N/A","CreatedAt":"2026-12-20 10:00:00 +0000 UTC","ID":"sha256:4b1f","Repository":"testenv/busybox","Size":"2.1MB","Tag":"1"}"#;
        let found = images(output);
        assert_eq!(
            (
                found[0].repository.as_str(),
                found[0].tag.as_str(),
                found[0].size.as_str()
            ),
            ("testenv/busybox", "1", "2.1MB")
        );
    }
}
