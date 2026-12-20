//! Port forwarding. Implemented by `moorline-forward`.

use crate::KResult;
use crate::ids::*;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ForwardKind {
    /// `-L bind_addr:bind_port:target_host:target_port`
    Local {
        bind_addr: String,
        bind_port: u16,
        target_host: String,
        target_port: u16,
    },
    /// `-R bind_addr:bind_port:target_host:target_port` (target is reached from this machine)
    Remote {
        bind_addr: String,
        bind_port: u16,
        target_host: String,
        target_port: u16,
    },
    /// `-D bind_addr:bind_port` — SOCKS5 (CONNECT only, no auth, IPv4/IPv6/domain)
    Dynamic { bind_addr: String, bind_port: u16 },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardSpec {
    pub host: HostId,
    pub kind: ForwardKind,
    /// Saved forwards start automatically when the host connects (done by the `ForwardManager`).
    pub auto_start: bool,
    pub label: Option<String>,
    /// MCP client that opened the forward; `None` = the user. Agents may close only their own.
    #[serde(default)]
    pub created_by: Option<String>,
    /// The manager closes the forward at this moment (agent forwards always have one).
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ForwardState {
    Starting,
    Listening { bound_port: u16 },
    Failed { error: String },
    Stopped,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardInfo {
    pub id: ForwardId,
    pub spec: ForwardSpec,
    pub state: ForwardState,
    pub active_connections: u32,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

#[async_trait]
pub trait ForwardManager: Send + Sync + 'static {
    async fn open(&self, spec: ForwardSpec) -> KResult<ForwardId>;
    async fn close(&self, id: ForwardId) -> KResult<()>;
    fn list(&self) -> Vec<ForwardInfo>;
}
