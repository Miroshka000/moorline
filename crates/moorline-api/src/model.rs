//! Persisted domain objects. Owned by the vault (`moorline-vault` stores them, every record
//! encrypted), read by everyone. Secrets are NOT in here: identities reference secret material
//! that only the vault can decrypt (see [`crate::store::SecretSource`]).

use crate::agent::AgentMode;
use crate::ids::*;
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
    Socks5 {
        address: String,
        port: u16,
        username: Option<String>,
        /// `Password` identity holding the proxy password.
        #[serde(default)]
        identity: Option<IdentityId>,
    },
    Http {
        address: String,
        port: u16,
        username: Option<String>,
        /// `Password` identity holding the proxy password.
        #[serde(default)]
        identity: Option<IdentityId>,
    },
    /// `ProxyCommand` — executed locally, stdio becomes the transport.
    Command { command: String },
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    pub parent: Option<GroupId>,
    pub sort_index: i32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Identity {
    pub id: IdentityId,
    pub label: String,
    pub kind: IdentityKind,
    pub created_at: DateTime<Utc>,
}

/// What kind of credential an identity is. The secret part lives encrypted in the vault.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum IdentityKind {
    /// Private key stored (encrypted) in the vault. `public_key` is OpenSSH text.
    StoredKey {
        public_key: String,
        has_passphrase: bool,
    },
    /// Private key file on disk; vault may hold its passphrase.
    KeyFile { path: String, has_passphrase: bool },
    /// Password stored in the vault.
    Password,
    /// Use the system SSH agent (optionally pin one key by fingerprint).
    Agent { fingerprint: Option<String> },
    /// Stored key + OpenSSH certificate.
    Certificate {
        public_key: String,
        certificate: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Snippet {
    pub id: SnippetId,
    pub name: String,
    /// Body with `{{var}}` placeholders, filled in by the UI before sending.
    pub body: String,
    pub description: String,
    pub tags: Vec<String>,
}

/// A trusted host key. Keys of saved hosts are keyed by `host`, so two `10.0.0.5:22` behind
/// different bastions never collide; `endpoint` alone keys quick connections and imported entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KnownHost {
    #[serde(default)]
    pub host: Option<HostId>,
    /// `host:port` as seen on the wire (after jump resolution); shown to the user.
    pub endpoint: String,
    pub key_type: String,
    /// `SHA256:...`
    pub fingerprint: String,
    pub public_key: String,
    pub first_seen: DateTime<Utc>,
}

/// One append-only audit record. Written by `moorline-agent` for every agent tool call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AuditEntry {
    pub seq: u64,
    pub at: DateTime<Utc>,
    /// MCP client name as reported by the bridge (e.g. "claude-desktop").
    pub client: String,
    pub tool: String,
    pub host: Option<HostId>,
    /// Arguments with secrets/redacted fields removed.
    pub args_summary: String,
    pub outcome: AuditOutcome,
    /// SHA-256 chain: hash(prev_hash || this entry) — tamper evidence.
    pub chain_hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AuditOutcome {
    Ok,
    Error { message: String },
    DeniedByPolicy,
    DeniedByUser,
    ApprovedByUser,
}
