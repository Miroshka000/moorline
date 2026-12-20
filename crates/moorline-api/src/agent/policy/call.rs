use super::{AgentMode, ToolClass};
use crate::agent::{RuleSubject, ToolName};
use crate::ids::{GroupId, HostId};

/// What a remote call part acts on; rules are matched against it.
///
/// | Tool | Subject |
/// |---|---|
/// | `exec` | `Command(command)` |
/// | `fs_*`, a remote side of `transfer`, `logs` with a file | `Path(path)` (both paths of a rename: two parts; a copied folder lists its `entries`) |
/// | `docker_compose`, `docker_image_action` build | `Path(project or context dir)` |
/// | `service_*`, `logs` with a unit | `Name(unit)` |
/// | `docker_logs`, `docker_container_action` | `Name(container)` |
/// | `docker_image_action`, `docker_image_transfer` | `Name(image)`; tag: `Name(target)` |
/// | `forward_open` | `Name("L:127.0.0.1:8080:db:5432")`, `R:…`, `D:127.0.0.1:1080` |
/// | `forward_close` | `Name(forward id)` |
/// | `host_status`, `docker_ps`, `docker_images` | `Name("")` |
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteSubject {
    Command(String),
    Path(String),
    Name(String),
}

impl RemoteSubject {
    /// The subject as rules see it.
    pub fn prepare(&self) -> RuleSubject {
        match self {
            Self::Command(command) => RuleSubject::command(command),
            Self::Path(path) => RuleSubject::path(path),
            Self::Name(name) => RuleSubject::name(name),
        }
    }
}

/// What `moorline-agent` learned about a local path while canonicalizing it (symlinks,
/// junctions, case on Windows). Which paths are sensitive is decided by [`super::evaluate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalPathKind {
    Regular,
    /// A UNC or device path, an alternate data stream, or a path that could not be canonicalized:
    /// always asks.
    Special,
    /// Inside Moorline's own config, data or runtime folder, or the running executable (the
    /// vault, the bridge token, `app_path`, TUI profiles): agents can never touch it.
    Moorline,
}

/// A file or folder inside a local folder the call copies, canonical like the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalEntry {
    pub path: String,
    pub kind: LocalPathKind,
}

/// The facts about a host the policy needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFacts {
    pub id: HostId,
    pub mode: AgentMode,
    /// The host's group and all its ancestors.
    pub groups: Vec<GroupId>,
    pub tags: Vec<String>,
}

/// One thing a tool call touches.
///
/// When the call copies a folder, its part also lists everything inside (`entries`), so a
/// `.ssh` or `.env` deep in the tree is seen. Entries can only make the decision stricter: deny
/// and ask rules, Moorline's files, sensitive and code paths apply to each, while the mode,
/// allow rules and grants are settled by the folder itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallPart {
    /// An action on a saved host.
    Remote {
        host: HostFacts,
        class: ToolClass,
        subject: RemoteSubject,
        /// Absolute paths inside the folder `subject` names; empty for anything else.
        entries: Vec<String>,
    },
    /// A file or folder on this machine that the call reads or writes. `path` is canonical,
    /// with `/` separators.
    Local {
        path: String,
        kind: LocalPathKind,
        entries: Vec<LocalEntry>,
    },
}

/// A tool call as the policy sees it. A call without parts (a listing) is allowed; its
/// implementation must still drop hidden hosts from the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyCall {
    pub tool: ToolName,
    /// MCP client name from the bridge handshake.
    pub client: String,
    pub parts: Vec<CallPart>,
}
