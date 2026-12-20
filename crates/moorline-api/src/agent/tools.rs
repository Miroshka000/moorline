//! Request and result types of the agent tools (one MCP tool per [`super::ToolName`]).

use super::policy::AgentMode;
use crate::ids::*;
use crate::sftp::{ConflictPolicy, FileEntry};
use crate::ssh::ExecOutput;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Host reference accepted from agents: UUID or exact label.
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

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecReq {
    pub host: HostRef,
    pub command: String,
    pub cwd: Option<String>,
    /// Default 60. Above `background_after_secs` the call returns a job instead of blocking.
    pub timeout_secs: Option<u64>,
    /// Default 20s. Set 0 to always return a job.
    pub background_after_secs: Option<u64>,
    pub sudo: bool,
    pub stdin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExecResult {
    Done(ExecOutput),
    Background { job: JobId },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct JobReq {
    pub job: JobId,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct JobStatus {
    pub job: JobId,
    pub running: bool,
    /// Last N lines so far.
    pub stdout_tail: String,
    pub stderr_tail: String,
    pub result: Option<ExecOutput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsListReq {
    pub host: HostRef,
    pub path: String,
    pub show_hidden: bool,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsListResult {
    pub path: String,
    pub entries: Vec<FileEntry>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsReadReq {
    pub host: HostRef,
    pub path: String,
    pub offset: Option<u64>,
    /// Default 64 KiB, max 1 MiB.
    pub length: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsReadResult {
    pub path: String,
    pub offset: u64,
    pub total_size: u64,
    /// UTF-8 text, or base64 when `is_base64`.
    pub content: String,
    pub is_base64: bool,
    pub eof: bool,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsWriteReq {
    pub host: HostRef,
    pub path: String,
    pub content: String,
    pub is_base64: bool,
    pub mode: Option<u32>,
    /// Optimistic lock: refuse if the file changed since you read it.
    pub expect_sha256: Option<String>,
    pub create_dirs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FsOp {
    Mkdir { path: String, recursive: bool },
    Remove { path: String, recursive: bool },
    Rename { from: String, to: String },
    Chmod { path: String, mode: u32 },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsOpReq {
    pub host: HostRef,
    pub op: FsOp,
}

/// `local:` paths are on the machine running moorline (the user's PC).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEndpoint {
    Local { path: String },
    Remote { host: HostRef, path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TransferReq {
    pub source: AgentEndpoint,
    pub destination: AgentEndpoint,
    pub recursive: bool,
    pub on_conflict: ConflictPolicy,
    pub verify: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TransferStatusReq {
    pub transfer: TransferId,
}

// --- docker ---

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerPsReq {
    pub host: HostRef,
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
    pub container: String,
    pub tail: Option<u32>,
    pub since: Option<String>,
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
    pub container: String,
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
        image: String,
    },
    Push {
        image: String,
    },
    Remove {
        image: String,
        force: bool,
    },
    Tag {
        source: String,
        target: String,
    },
    /// `docker build` in `context_dir` on the host.
    Build {
        context_dir: String,
        tag: String,
        dockerfile: Option<String>,
    },
    Prune {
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
    pub project_dir: String,
    pub action: ComposeAction,
    pub services: Vec<String>,
}

/// `docker save | docker load` streamed host→host through moorline, no registry, no temp files.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DockerImageTransferReq {
    pub from: HostRef,
    pub to: HostRef,
    pub image: String,
}

// --- systemd / logs ---

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServiceReq {
    pub host: HostRef,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServiceStatus {
    pub unit: String,
    pub active: String,
    pub sub: String,
    pub enabled: String,
    pub since: Option<String>,
    pub main_pid: Option<u32>,
    pub recent_log: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
    Reload,
    Enable,
    Disable,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServiceActionReq {
    pub host: HostRef,
    pub unit: String,
    pub action: ServiceAction,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum LogSource {
    Journal { unit: Option<String> },
    File { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LogsReq {
    pub host: HostRef,
    pub source: LogSource,
    pub since: Option<String>,
    pub lines: Option<u32>,
    pub grep: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TextResult {
    pub text: String,
    pub truncated: bool,
}

// --- forwards / audit ---

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardOpenReq {
    pub host: HostRef,
    pub kind: crate::forward::ForwardKind,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardCloseReq {
    pub forward: ForwardId,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AuditTailReq {
    pub limit: Option<u32>,
}
