use crate::agent::AgentMode;
use crate::ids::{GroupId, HostId, IdentityId, SnippetId};
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest jump chain after expanding the jump hosts' own chains.
pub const MAX_JUMP_DEPTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Host {
    pub id: HostId,
    /// Display name. Not unique: an agent naming an ambiguous label gets `KError::Ambiguous`.
    pub label: String,
    pub address: String,
    pub port: u16,
    pub username: String,
    pub group: Option<GroupId>,
    pub tags: Vec<String>,
    /// Preferred identity; `None` = try agent, then default keys, then ask.
    pub identity: Option<IdentityId>,
    /// Jump chain, outermost first (`ProxyJump a,b` → `[a, b]`). Each jump host's own chain is
    /// expanded before it; a cycle or a chain longer than [`MAX_JUMP_DEPTH`] is `KError::Invalid`.
    pub jump_hosts: Vec<HostId>,
    pub proxy: Option<ProxySpec>,
    pub agent_forwarding: bool,
    pub keepalive_secs: Option<u32>,
    pub env: BTreeMap<String, String>,
    /// Run after the shell opens (e.g. `tmux new -As main`).
    pub startup_command: Option<String>,
    /// Snippets pinned to this host in the UI.
    pub pinned_snippets: Vec<SnippetId>,
    /// What AI agents may do on this host. Default: `ReadOnly`; only the user changes it.
    #[serde(default)]
    pub agent_mode: AgentMode,
    pub appearance: HostAppearance,
    pub notes: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProxySpec {
    Socks5(ProxyServer),
    /// HTTP `CONNECT`.
    Http(ProxyServer),
    /// `ProxyCommand` — executed locally, stdio becomes the transport. `command` keeps the ssh
    /// `%` tokens as written (an import never expands them); the connector expands `%h`, `%p`,
    /// `%r` and `%%` for the hop right before running it, like `ssh`.
    Command {
        command: String,
    },
}

/// A SOCKS5 or HTTP proxy in front of the host.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProxyServer {
    pub address: String,
    pub port: u16,
    pub username: Option<String>,
    /// `Password` identity holding the proxy password.
    pub identity: Option<IdentityId>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct HostAppearance {
    /// `#rrggbb` accent for the tab strip; `None` = theme default.
    pub color: Option<String>,
    /// Name of a built-in icon (os logo etc.).
    pub icon: Option<String>,
    /// Terminal theme override by name.
    pub terminal_theme: Option<String>,
}
