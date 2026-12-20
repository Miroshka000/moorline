use crate::agent::AgentMode;
use crate::ids::HostId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Host reference accepted from agents: UUID, or a label that only one visible host has.
pub type HostRef = String;

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct HostsListReq {
    pub tag: Option<String>,
    pub query: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HostSummary {
    pub id: HostId,
    pub label: String,
    pub address: String,
    pub username: String,
    pub tags: Vec<String>,
    pub mode: AgentMode,
    pub connected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HostReq {
    pub host: HostRef,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct HostStatus {
    pub host: HostSummary,
    pub os: Option<String>,
    pub kernel: Option<String>,
    pub uptime_secs: Option<u64>,
    pub load: Option<[f32; 3]>,
    pub cpu_count: Option<u32>,
    pub mem_total_mb: Option<u64>,
    pub mem_used_mb: Option<u64>,
    pub disks: Vec<DiskUsage>,
    pub docker_available: bool,
    pub systemd_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DiskUsage {
    pub mount: String,
    pub total_mb: u64,
    pub used_mb: u64,
}
