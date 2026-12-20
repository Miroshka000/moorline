//! Port forwarding. Implemented by `moorline-forward`.

use crate::KResult;
use crate::agent::ToolClass;
use crate::ids::*;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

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

impl ForwardKind {
    /// How an agent's forward is classed: a local or SOCKS listener on loopback is a targeted
    /// change; a listener others can reach, or any `-R` (it exposes this machine's network to
    /// the server), is Dangerous.
    pub fn class(&self) -> ToolClass {
        match self {
            ForwardKind::Local { bind_addr, .. } | ForwardKind::Dynamic { bind_addr, .. }
                if is_loopback(bind_addr) =>
            {
                ToolClass::Write
            }
            ForwardKind::Local { .. }
            | ForwardKind::Dynamic { .. }
            | ForwardKind::Remote { .. } => ToolClass::Dangerous,
        }
    }
}

/// `localhost`, `127.x.x.x` or `::1` (also in brackets).
fn is_loopback(addr: &str) -> bool {
    let addr = addr.trim_start_matches('[').trim_end_matches(']');
    addr.eq_ignore_ascii_case("localhost")
        || addr.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardSpec {
    pub host: HostId,
    pub kind: ForwardKind,
    /// Saved forwards start automatically when the host connects (done by the `ForwardManager`).
    pub auto_start: bool,
    pub label: Option<String>,
    /// MCP client that opened the forward; `None` = the user. Agents may close only their own.
    pub created_by: Option<String>,
    /// The manager closes the forward at this moment (agent forwards always have one).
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

#[cfg(test)]
mod tests {
    use super::*;

    fn local(bind_addr: &str) -> ForwardKind {
        ForwardKind::Local {
            bind_addr: bind_addr.into(),
            bind_port: 8080,
            target_host: "db".into(),
            target_port: 5432,
        }
    }

    #[test]
    fn only_loopback_listeners_are_plain_writes() {
        for addr in [
            "127.0.0.1",
            "127.0.0.2",
            "localhost",
            "LOCALHOST",
            "::1",
            "[::1]",
        ] {
            assert_eq!(local(addr).class(), ToolClass::Write, "{addr}");
        }
        for addr in ["0.0.0.0", "::", "192.168.1.5", "example.com", ""] {
            assert_eq!(local(addr).class(), ToolClass::Dangerous, "{addr}");
        }
        let socks = ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 1080,
        };
        assert_eq!(socks.class(), ToolClass::Write);
        let remote = ForwardKind::Remote {
            bind_addr: "127.0.0.1".into(),
            bind_port: 9000,
            target_host: "localhost".into(),
            target_port: 3000,
        };
        assert_eq!(remote.class(), ToolClass::Dangerous);
    }
}
