use crate::KResult;
use crate::ids::{HostId, TransferId};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One side of a transfer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Endpoint {
    Local {
        path: String,
    },
    /// Resolved to a session by the engine (connects if needed).
    Remote {
        host: HostId,
        path: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    Overwrite,
    Skip,
    /// Continue a partial copy (`<name>.moorline-part`) by size and mtime.
    Resume,
    Rename,
    #[default]
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TransferSpec {
    pub source: Endpoint,
    pub destination: Endpoint,
    /// Copy directories recursively.
    pub recursive: bool,
    pub on_conflict: ConflictPolicy,
    /// Preserve mode and mtime.
    pub preserve: bool,
    /// Verify with SHA-256 after copy (reads destination again).
    pub verify: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum TransferState {
    Queued,
    Running,
    Paused,
    Done,
    Failed { error: String },
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TransferProgress {
    pub id: TransferId,
    pub state: TransferState,
    pub files_total: u64,
    pub files_done: u64,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub bytes_per_sec: u64,
    pub current_file: Option<String>,
}

/// Queue of transfers. Local↔remote and remote↔remote (streamed through this machine,
/// no temp files). Parallel chunked reads/writes, resume by size+mtime, bounded memory.
#[async_trait]
pub trait TransferEngine: Send + Sync + 'static {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId>;
    async fn pause(&self, id: TransferId) -> KResult<()>;
    async fn resume(&self, id: TransferId) -> KResult<()>;
    async fn cancel(&self, id: TransferId) -> KResult<()>;
    fn status(&self, id: TransferId) -> Option<TransferProgress>;
    fn list(&self) -> Vec<TransferProgress>;
}
