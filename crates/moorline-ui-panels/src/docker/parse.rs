//! Reading `docker ps` / `docker images` output printed with `--format '{{json .}}'`.

use chrono::{DateTime, Utc};
use moorline_api::agent::{Container, DockerImage};
use moorline_api::{KError, KResult};
use serde::Deserialize;
use serde::de::DeserializeOwned;

/// Compose writes the project name into this container label.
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

fn json_lines<T: DeserializeOwned>(output: &str) -> KResult<Vec<T>> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| {
            serde_json::from_str(line)
                .map_err(|error| KError::Remote(format!("unexpected docker output: {error}")))
        })
        .collect()
}

/// `a=1,com.docker.compose.project=shop` → `Some("shop")`.
fn compose_project(labels: &str) -> Option<String> {
    labels
        .split(',')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == COMPOSE_PROJECT_LABEL)
        .map(|(_, value)| value.to_owned())
        .filter(|value| !value.is_empty())
}

/// Containers in the order docker printed them (newest first).
pub fn containers(output: &str) -> KResult<Vec<Container>> {
    Ok(json_lines::<PsLine>(output)?
        .into_iter()
        .map(|line| Container {
            compose_project: compose_project(&line.labels),
            id: line.id,
            // A container has one name unless it is linked; the first is the one to act on.
            name: line.names.split(',').next().unwrap_or_default().to_owned(),
            image: line.image,
            state: line.state,
            status: line.status,
            ports: line.ports,
        })
        .collect())
}

/// Images in the order docker printed them (newest first).
pub fn images(output: &str) -> KResult<Vec<DockerImage>> {
    Ok(json_lines::<ImageLine>(output)?
        .into_iter()
        .map(|line| DockerImage {
            id: line.id,
            repository: line.repository,
            tag: line.tag,
            size: line.size,
            created: line.created_at,
        })
        .collect())
}

/// `2026-12-18 14:02:11 +0000 UTC`, as docker prints when an image was made.
pub fn created_at(text: &str) -> Option<DateTime<Utc>> {
    let (date_time_offset, _zone) = text.rsplit_once(' ')?;
    let at = DateTime::parse_from_str(date_time_offset, "%Y-%m-%d %H:%M:%S %z").ok()?;
    Some(at.with_timezone(&Utc))
}

/// `repository:tag`, or the id for an untagged (`<none>`) image: what `docker rmi` accepts.
pub fn image_reference(image: &DockerImage) -> String {
    if image.repository == "<none>" || image.tag == "<none>" {
        image.id.clone()
    } else {
        format!("{}:{}", image.repository, image.tag)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Shapes printed by Docker 29 (`docker ps --all --format '{{json .}}'`).
    const PS: &str = r#"{"Command":"\"sh -c 'i=0; whi…\"","CreatedAt":"2026-12-20 10:00:00 +0000 UTC","ID":"3f2a9c01b7d4","Image":"testenv/busybox:1","Labels":"","LocalVolumes":"0","Mounts":"","Names":"ticker","Networks":"bridge","Ports":"","RunningFor":"2 hours ago","Size":"0B","State":"running","Status":"Up 2 hours"}
{"ID":"7c1e0d9a2b33","Image":"postgres:17","Labels":"com.docker.compose.service=db,com.docker.compose.project=shop","Names":"shop-db-1","Ports":"5432/tcp","State":"exited","Status":"Exited (0) 2 days ago"}
"#;

    const IMAGES: &str = r#"{"Containers":"N/A","CreatedAt":"2026-12-18 14:02:11 +0000 UTC","CreatedSince":"2 days ago","Digest":"\u003cnone\u003e","ID":"4b1f9a2c0d1e","Repository":"testenv/busybox","SharedSize":"N/A","Size":"1.2MB","Tag":"1","UniqueSize":"N/A","VirtualSize":"1.2MB"}
{"ID":"9e0d7c33aa01","Repository":"\u003cnone\u003e","Tag":"\u003cnone\u003e","Size":"438MB","CreatedAt":"2026-12-01 09:00:00 +0000 UTC"}"#;

    #[test]
    fn reads_containers_with_their_compose_project() {
        let list = containers(PS).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "ticker");
        assert_eq!(list[0].state, "running");
        assert_eq!(list[0].compose_project, None);
        assert_eq!(list[1].compose_project.as_deref(), Some("shop"));
        assert_eq!(list[1].ports, "5432/tcp");
    }

    #[test]
    fn reads_images_and_names_untagged_ones_by_id() {
        let list = images(IMAGES).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(image_reference(&list[0]), "testenv/busybox:1");
        assert_eq!(list[0].size, "1.2MB");
        assert_eq!(image_reference(&list[1]), "9e0d7c33aa01");
    }

    #[test]
    fn the_time_an_image_was_made_is_read_with_its_offset() {
        let utc = created_at("2026-12-18 14:02:11 +0000 UTC").unwrap();
        assert_eq!(utc.to_rfc3339(), "2026-12-18T14:02:11+00:00");
        assert_eq!(created_at("2026-12-18 17:02:11 +0300 MSK"), Some(utc));
        assert_eq!(created_at("2 days ago"), None);
        assert_eq!(created_at(""), None);
    }

    #[test]
    fn empty_output_is_an_empty_list() {
        assert!(containers("").unwrap().is_empty());
        assert!(images("\n\n").unwrap().is_empty());
    }

    #[test]
    fn anything_else_is_an_error_not_a_guess() {
        assert!(matches!(
            containers("Cannot connect to the Docker daemon"),
            Err(KError::Remote(_))
        ));
    }

    #[test]
    fn linked_containers_act_on_their_first_name() {
        let line = r#"{"ID":"1","Names":"web,other/alias","Image":"x"}"#;
        assert_eq!(containers(line).unwrap()[0].name, "web");
    }
}
