use super::HostRef;
use crate::agent::ToolClass;
use crate::shell::{DockerName, ImageRef, RemotePath, Since};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerPsReq {
    pub host: HostRef,
    /// Include stopped containers.
    #[serde(default)]
    pub all: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Container {
    pub id: String,
    pub name: String,
    pub image: String,
    pub state: String,
    pub status: String,
    pub ports: String,
    pub compose_project: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerLogsReq {
    pub host: HostRef,
    pub container: DockerName,
    /// Last lines to return.
    #[serde(default = "super::limits::default_log_lines")]
    pub tail: u32,
    pub since: Option<Since>,
    /// Plain substring, applied by moorline after reading.
    pub grep: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
    Pause,
    Unpause,
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerContainerReq {
    pub host: HostRef,
    pub container: DockerName,
    pub action: ContainerAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerImage {
    pub id: String,
    pub repository: String,
    pub tag: String,
    pub size: String,
    pub created: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum ImageAction {
    Pull {
        image: ImageRef,
    },
    Push {
        image: ImageRef,
    },
    Remove {
        image: ImageRef,
        #[serde(default)]
        force: bool,
    },
    Tag {
        source: ImageRef,
        target: ImageRef,
    },
    /// `docker build` in `context_dir` on the host.
    Build {
        context_dir: RemotePath,
        tag: ImageRef,
        dockerfile: Option<RemotePath>,
    },
    Prune {
        #[serde(default)]
        all: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerImageReq {
    pub host: HostRef,
    pub action: ImageAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ComposeAction {
    Up,
    Down,
    Ps,
    Logs,
    Pull,
    Restart,
    Config,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerComposeReq {
    pub host: HostRef,
    pub project_dir: RemotePath,
    pub action: ComposeAction,
    /// Empty = every service of the project.
    #[serde(default)]
    pub services: Vec<DockerName>,
}

/// `docker save | docker load` streamed host→host through moorline, no registry, no temp files.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerImageTransferReq {
    pub from: HostRef,
    pub to: HostRef,
    pub image: ImageRef,
}

impl ContainerAction {
    /// Stopping or removing a container is Dangerous; the rest is a targeted change.
    pub fn class(&self) -> ToolClass {
        match self {
            ContainerAction::Stop | ContainerAction::Remove => ToolClass::Dangerous,
            ContainerAction::Start
            | ContainerAction::Restart
            | ContainerAction::Pause
            | ContainerAction::Unpause => ToolClass::Write,
        }
    }
}

impl ImageAction {
    /// Build runs arbitrary Dockerfile steps (Exec); push publishes and remove/prune destroy
    /// (Dangerous); pull and tag are targeted changes.
    pub fn class(&self) -> ToolClass {
        match self {
            ImageAction::Pull { .. } | ImageAction::Tag { .. } => ToolClass::Write,
            ImageAction::Build { .. } => ToolClass::Exec,
            ImageAction::Push { .. } | ImageAction::Remove { .. } | ImageAction::Prune { .. } => {
                ToolClass::Dangerous
            }
        }
    }
}

impl ComposeAction {
    /// `down` is Dangerous; `ps`/`logs`/`config` only read.
    pub fn class(&self) -> ToolClass {
        match self {
            ComposeAction::Ps | ComposeAction::Logs | ComposeAction::Config => ToolClass::Read,
            ComposeAction::Up | ComposeAction::Pull | ComposeAction::Restart => ToolClass::Write,
            ComposeAction::Down => ToolClass::Dangerous,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_actions_follow_the_class_table() {
        for (action, class) in [
            (ContainerAction::Start, ToolClass::Write),
            (ContainerAction::Restart, ToolClass::Write),
            (ContainerAction::Pause, ToolClass::Write),
            (ContainerAction::Unpause, ToolClass::Write),
            (ContainerAction::Stop, ToolClass::Dangerous),
            (ContainerAction::Remove, ToolClass::Dangerous),
        ] {
            assert_eq!(action.class(), class, "{action:?}");
        }
    }

    #[test]
    fn image_actions_follow_the_class_table() {
        let image = || ImageRef::new("app:1").unwrap();
        for (action, class) in [
            (ImageAction::Pull { image: image() }, ToolClass::Write),
            (
                ImageAction::Tag {
                    source: image(),
                    target: image(),
                },
                ToolClass::Write,
            ),
            (
                ImageAction::Build {
                    context_dir: RemotePath::new("/srv/app").unwrap(),
                    tag: image(),
                    dockerfile: None,
                },
                ToolClass::Exec,
            ),
            (ImageAction::Push { image: image() }, ToolClass::Dangerous),
            (
                ImageAction::Remove {
                    image: image(),
                    force: false,
                },
                ToolClass::Dangerous,
            ),
            (ImageAction::Prune { all: false }, ToolClass::Dangerous),
        ] {
            assert_eq!(action.class(), class, "{action:?}");
        }
    }

    #[test]
    fn compose_actions_follow_the_class_table() {
        for (action, class) in [
            (ComposeAction::Ps, ToolClass::Read),
            (ComposeAction::Logs, ToolClass::Read),
            (ComposeAction::Config, ToolClass::Read),
            (ComposeAction::Up, ToolClass::Write),
            (ComposeAction::Pull, ToolClass::Write),
            (ComposeAction::Restart, ToolClass::Write),
            (ComposeAction::Down, ToolClass::Dangerous),
        ] {
            assert_eq!(action.class(), class, "{action:?}");
        }
    }
}
