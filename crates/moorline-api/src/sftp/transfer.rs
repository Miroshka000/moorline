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
    /// Files being copied right now (several at once, see [`TransferEngine`]).
    pub active_files: Vec<String>,
    /// Source paths left out: links with this machine on either end, special files, names that
    /// are not UTF-8. At most [`TRANSFER_SKIPPED_SHOWN`]; `skipped_total` counts all.
    #[serde(default)]
    pub skipped: Vec<String>,
    #[serde(default)]
    pub skipped_total: u64,
}

/// Longest [`TransferProgress::skipped`] list: progress goes out several times a second.
pub const TRANSFER_SKIPPED_SHOWN: usize = 100;

/// One read or write request of the pipeline inside a file.
pub const TRANSFER_CHUNK_BYTES: usize = 256 * 1024;
/// Requests in flight per file (64 × 256 KiB = 16 MiB): hides the round trip like FileZilla's
/// pipelining does.
pub const TRANSFER_REQUESTS_IN_FLIGHT: usize = 64;
/// Files larger than this are split into segments copied over several connections at once.
pub const SEGMENTED_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Queue of transfers. Local↔remote and remote↔remote (streamed through this machine,
/// no temp files), resume by size+mtime, bounded memory. Parallel on three levels, so one TCP
/// stream or one SSH window never caps the speed:
/// - up to `Settings::transfer_parallel_files` files at once;
/// - `Settings::transfer_connections_per_host` SSH connections of its own per host
///   (`ConnectOptions { reuse: false }`, each with its own `sftp-server`), so terminals on the
///   shared session stay responsive; files over [`SEGMENTED_FILE_BYTES`] are split across them;
/// - inside a file, [`TRANSFER_REQUESTS_IN_FLIGHT`] requests of [`TRANSFER_CHUNK_BYTES`].
#[async_trait]
pub trait TransferEngine: Send + Sync + 'static {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId>;
    async fn pause(&self, id: TransferId) -> KResult<()>;
    async fn resume(&self, id: TransferId) -> KResult<()>;
    async fn cancel(&self, id: TransferId) -> KResult<()>;
    fn status(&self, id: TransferId) -> Option<TransferProgress>;
    fn list(&self) -> Vec<TransferProgress>;
}
