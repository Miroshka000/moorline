//! Request and result types of the agent tools (one MCP tool per [`super::ToolName`]).
//!
//! Every flag and list in a request has a default, so a model may leave it out.

use super::policy::AgentMode;
use crate::ids::*;
use crate::sftp::{ConflictPolicy, FileEntry};
use crate::ssh::ExecOutput;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Default size of one tool result (≈4k tokens).
pub const DEFAULT_RESULT_BYTES: usize = 16 * 1024;
/// Hard cap of one tool result (≈12k tokens; Claude Code's default MCP output limit is 25k tokens).
pub const MAX_RESULT_BYTES: usize = 48 * 1024;
/// Items in a list result when no `limit` is given; lists are also cut to `MAX_RESULT_BYTES`.
pub const DEFAULT_LIST_LIMIT: u32 = 100;
pub const MAX_LIST_LIMIT: u32 = 500;
/// Lines `fs_read` returns when `max_lines` is not given.
pub const DEFAULT_READ_LINES: u32 = 400;
/// Largest file `fs_write` writes and `fs_read` hashes.
pub const MAX_FS_WRITE_BYTES: u64 = 1024 * 1024;
/// Output a background job keeps per stream; older output is dropped.
pub const JOB_OUTPUT_KEPT_BYTES: usize = 1024 * 1024;
/// Lifetime of an agent forward when `ttl_minutes` is not given, and its maximum.
pub const DEFAULT_FORWARD_TTL_MINUTES: u32 = 60;
pub const MAX_FORWARD_TTL_MINUTES: u32 = 24 * 60;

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

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecReq {
    pub host: HostRef,
    pub command: String,
    pub cwd: Option<String>,
    /// Default 60. On timeout the remote processes are killed.
    pub timeout_secs: Option<u64>,
    /// Default 20s. Longer runs return a job instead of blocking. Set 0 to always return a job.
    pub background_after_secs: Option<u64>,
    /// Run with `sudo -n` (never prompts for a password). Always asks the user.
    #[serde(default)]
    pub sudo: bool,
    pub stdin: Option<String>,
}

/// Output is cut to `DEFAULT_RESULT_BYTES`, keeping its head and tail (`truncated` is set).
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
pub struct JobStatusReq {
    pub job: JobId,
    /// `stdout_next` from the previous call; 0 = from the start.
    #[serde(default)]
    pub stdout_from: u64,
    /// `stderr_next` from the previous call; 0 = from the start.
    #[serde(default)]
    pub stderr_from: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct JobStatus {
    pub job: JobId,
    pub running: bool,
    /// Output from `stdout_from` on, at most `DEFAULT_RESULT_BYTES` per stream.
    pub stdout: String,
    pub stdout_next: u64,
    pub stderr: String,
    pub stderr_next: u64,
    /// Part of the requested output was already dropped (a job keeps the last 1 MiB per stream).
    pub missed: bool,
    pub result: Option<ExecOutput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsListReq {
    pub host: HostRef,
    pub path: String,
    #[serde(default)]
    pub show_hidden: bool,
    pub cursor: Option<String>,
    /// Default `DEFAULT_LIST_LIMIT`, at most `MAX_LIST_LIMIT`.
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
    /// First line to return, counted from 0.
    #[serde(default)]
    pub offset_line: u64,
    /// Default `DEFAULT_READ_LINES`; the result is also cut to `MAX_RESULT_BYTES`.
    pub max_lines: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsReadResult {
    pub path: String,
    pub total_size: u64,
    pub offset_line: u64,
    /// Pass as `offset_line` to read on; `None` at end of file.
    pub next_line: Option<u64>,
    /// UTF-8 text, or base64 of the same bytes when `is_base64`.
    pub content: String,
    pub is_base64: bool,
    /// SHA-256 of the whole file, only when this result holds all of it; pass it to
    /// `fs_write.expect_sha256`.
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsWriteReq {
    pub host: HostRef,
    pub path: String,
    /// At most `MAX_FS_WRITE_BYTES` after decoding.
    pub content: String,
    #[serde(default)]
    pub is_base64: bool,
    pub mode: Option<u32>,
    /// Optimistic lock: fail with `KError::Conflict` if the file changed since you read it.
    pub expect_sha256: Option<String>,
    #[serde(default)]
    pub create_dirs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FsOp {
    Mkdir {
        path: String,
        #[serde(default)]
        recursive: bool,
    },
    /// Recursive removal never follows symlinks.
    Remove {
        path: String,
        #[serde(default)]
        recursive: bool,
    },
    Rename {
        from: String,
        to: String,
    },
    Chmod {
        path: String,
        mode: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsOpReq {
    pub host: HostRef,
    pub op: FsOp,
}

/// `Local` paths are on the machine running moorline (the user's PC): they follow the user's
/// local access mode, sensitive paths always ask, and Moorline's own secrets are refused.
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
    #[serde(default)]
    pub recursive: bool,
    /// Default `fail`.
    #[serde(default)]
    pub on_conflict: ConflictPolicy,
    #[serde(default)]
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
    pub container: String,
    /// Default 200 lines.
    pub tail: Option<u32>,
    /// `30m`, `2h`, `1d`, `2026-12-20`, `2026-12-20 14:05` or RFC 3339.
    pub since: Option<String>,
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
        #[serde(default)]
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
    pub project_dir: String,
    pub action: ComposeAction,
    /// Empty = every service of the project.
    #[serde(default)]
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

/// Files are read over SFTP, never through a shell.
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
    /// `30m`, `2h`, `1d`, `2026-12-20`, `2026-12-20 14:05` or RFC 3339.
    pub since: Option<String>,
    /// Default 200.
    pub lines: Option<u32>,
    /// Plain substring, applied by moorline after reading.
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
    /// Default `DEFAULT_FORWARD_TTL_MINUTES`, at most `MAX_FORWARD_TTL_MINUTES`.
    pub ttl_minutes: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ForwardListReq {}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardCloseReq {
    pub forward: ForwardId,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AuditTailReq {
    /// Default 50.
    pub limit: Option<u32>,
}
