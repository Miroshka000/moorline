//! The AI-agent tool surface. `moorline-agent` implements [`AgentService`] on top of the
//! core traits; `moorline-mcp` exposes each method 1:1 as an MCP tool (tool name =
//! [`ToolName`] in snake_case, input schema = the request type's JsonSchema).
//!
//! Design rules (keep tool results small and predictable for the model):
//! - Hosts are referenced by `host` (id **or** exact label). Agents never see keys or passwords.
//! - Every list result is bounded and carries `next_cursor` when there is more.
//! - Long work returns a `JobId`/`TransferId`; poll with `job_status` / `transfer_status`.
//! - Every call is classified ([`ToolClass`]), checked against the host's [`AgentPolicy`],
//!   possibly approved by a human in the app, and appended to the audit log.

use crate::KResult;
use crate::ids::*;
use crate::model::{AgentPolicy, AuditEntry};
use crate::sftp::{ConflictPolicy, FileEntry, TransferProgress};
use crate::ssh::ExecOutput;
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Host reference accepted from agents: UUID or exact label.
pub type HostRef = String;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolClass {
    /// No side effects.
    Read,
    /// Changes state but is routine (write a file, restart a service, pull an image).
    Write,
    /// Destructive or wide-impact (rm -r, docker rm/prune, reboot, raw `exec` with sudo).
    /// Always asks a human, even under `AgentPolicy::Allow`.
    Dangerous,
}

/// Decision table (implemented in `moorline-agent::policy`, tested exhaustively):
/// Hidden → host invisible, every call `PolicyDenied`
/// ReadOnly → Read ok; Write/Dangerous `PolicyDenied`
/// Ask → Read ok; Write/Dangerous need approval
/// Allow → Read/Write ok; Dangerous needs approval
pub fn needs_approval(policy: AgentPolicy, class: ToolClass) -> Option<bool> {
    use AgentPolicy::*;
    use ToolClass::*;
    match (policy, class) {
        (Hidden, _) => None,
        (ReadOnly, Read) => Some(false),
        (ReadOnly, _) => None,
        (Ask, Read) => Some(false),
        (Ask, _) => Some(true),
        (Allow, Dangerous) => Some(true),
        (Allow, _) => Some(false),
    }
}

// ---------- approvals ----------

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ApprovalRequest {
    pub id: ApprovalId,
    pub client: String,
    pub tool: String,
    pub host: Option<HostId>,
    pub host_label: Option<String>,
    pub class: ToolClass,
    /// One-line human summary, e.g. "restart nginx.service on prod-1".
    pub summary: String,
    /// Exact command / path / payload preview shown in the dialog.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ApprovalDecision {
    Deny,
    AllowOnce,
    /// Allow the same tool on the same host for N minutes (UI offers 10/60).
    AllowFor {
        minutes: u32,
    },
}

/// The app implements this with its approval bar; headless mode denies everything that needs approval.
#[async_trait]
pub trait Approver: Send + Sync + 'static {
    async fn request(&self, req: ApprovalRequest) -> ApprovalDecision;
}

// ---------- tool requests / results ----------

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
    pub policy: AgentPolicy,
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

/// Context of one tool call (who is calling). Filled by the IPC server from the bridge handshake.
#[derive(Debug, Clone)]
pub struct CallContext {
    pub client: String,
}

/// Stable tool names. The MCP tool list is emitted in exactly this order (prompt-cache friendly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolName {
    HostsList,
    HostStatus,
    Exec,
    JobStatus,
    JobCancel,
    FsList,
    FsRead,
    FsWrite,
    FsOp,
    Transfer,
    TransferStatus,
    DockerPs,
    DockerLogs,
    DockerContainer,
    DockerImages,
    DockerImage,
    DockerCompose,
    DockerImageTransfer,
    ServiceStatus,
    ServiceAction,
    Logs,
    ForwardOpen,
    ForwardList,
    ForwardClose,
    AuditTail,
}

#[async_trait]
pub trait AgentService: Send + Sync + 'static {
    async fn hosts_list(&self, cx: &CallContext, req: HostsListReq) -> KResult<Vec<HostSummary>>;
    async fn host_status(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus>;

    async fn exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult>;
    async fn job_status(&self, cx: &CallContext, req: JobReq) -> KResult<JobStatus>;
    async fn job_cancel(&self, cx: &CallContext, req: JobReq) -> KResult<()>;

    async fn fs_list(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult>;
    async fn fs_read(&self, cx: &CallContext, req: FsReadReq) -> KResult<FsReadResult>;
    async fn fs_write(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()>;
    async fn fs_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()>;
    async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId>;
    async fn transfer_status(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress>;

    async fn docker_ps(&self, cx: &CallContext, req: DockerPsReq) -> KResult<Vec<Container>>;
    async fn docker_logs(&self, cx: &CallContext, req: DockerLogsReq) -> KResult<TextResult>;
    async fn docker_container(
        &self,
        cx: &CallContext,
        req: DockerContainerReq,
    ) -> KResult<TextResult>;
    async fn docker_images(&self, cx: &CallContext, req: HostReq) -> KResult<Vec<DockerImage>>;
    async fn docker_image(&self, cx: &CallContext, req: DockerImageReq) -> KResult<ExecResult>;
    async fn docker_compose(&self, cx: &CallContext, req: DockerComposeReq) -> KResult<ExecResult>;
    async fn docker_image_transfer(
        &self,
        cx: &CallContext,
        req: DockerImageTransferReq,
    ) -> KResult<JobId>;

    async fn service_status(&self, cx: &CallContext, req: ServiceReq) -> KResult<ServiceStatus>;
    async fn service_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus>;
    async fn logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult>;

    async fn forward_open(&self, cx: &CallContext, req: ForwardOpenReq) -> KResult<ForwardId>;
    async fn forward_list(&self, cx: &CallContext) -> KResult<Vec<crate::forward::ForwardInfo>>;
    async fn forward_close(&self, cx: &CallContext, req: ForwardCloseReq) -> KResult<()>;

    async fn audit_tail(&self, cx: &CallContext, req: AuditTailReq) -> KResult<Vec<AuditEntry>>;
}
