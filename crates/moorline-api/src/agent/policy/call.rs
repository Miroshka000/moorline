use super::{AgentMode, ToolClass};
use crate::agent::ToolName;
use crate::ids::{GroupId, HostId};

/// Where a local path falls, decided by `moorline-agent` after canonicalizing it
/// (symlinks, junctions, case on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalPathKind {
    Regular,
    /// On the built-in or user sensitive list, or a UNC/device path, or an alternate data stream.
    Sensitive,
    /// Moorline's own secrets (vault database, bridge token): never readable or writable by agents.
    MoorlineSecret,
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallPart {
    /// An action on a saved host. `subject` is what rules match: the command for `exec`, the
    /// normalized path for `fs_*` and `transfer`, the unit, container or image for the others.
    Remote {
        host: HostFacts,
        class: ToolClass,
        subject: String,
    },
    /// A file on this machine that the call reads (`write == false`) or writes. `path` is
    /// canonical, with `/` separators.
    Local {
        path: String,
        kind: LocalPathKind,
        write: bool,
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
