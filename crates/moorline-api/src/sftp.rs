//! Remote file system and the transfer engine. Implemented by `moorline-sftp`.

use crate::KResult;
use crate::ids::*;
use async_trait::async_trait;
use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    File,
    Dir,
    Symlink,
    Other,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FileEntry {
    pub name: String,
    /// Absolute remote path.
    pub path: String,
    pub kind: FileKind,
    pub size: u64,
    /// Unix mode bits.
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub owner: Option<String>,
    pub group: Option<String>,
    pub modified: Option<chrono::DateTime<chrono::Utc>>,
    pub symlink_target: Option<String>,
}

/// Remote filesystem over one SFTP subsystem channel. Cheap to clone (Arc inside).
#[async_trait]
pub trait RemoteFs: Send + Sync + 'static {
    async fn canonicalize(&self, path: &str) -> KResult<String>;
    async fn home_dir(&self) -> KResult<String>;
    async fn list(&self, path: &str) -> KResult<Vec<FileEntry>>;
    async fn stat(&self, path: &str) -> KResult<FileEntry>;
    async fn read_range(&self, path: &str, offset: u64, len: u64) -> KResult<Bytes>;
    /// Atomic replace: write to `path.moorline-tmp-<rand>` then rename.
    /// `expect_sha256`: fail with `KError::Conflict` if the current file hash differs (optimistic lock).
    async fn write_file(
        &self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<String>,
    ) -> KResult<()>;
    async fn mkdir(&self, path: &str, recursive: bool) -> KResult<()>;
    /// Recursive removal never follows symlinks: a link is removed, not what it points to.
    async fn remove(&self, path: &str, recursive: bool) -> KResult<()>;
    async fn rename(&self, from: &str, to: &str) -> KResult<()>;
    async fn chmod(&self, path: &str, mode: u32) -> KResult<()>;
    async fn symlink(&self, target: &str, link: &str) -> KResult<()>;
}

#[async_trait]
pub trait RemoteFsFactory: Send + Sync + 'static {
    /// Opens (or reuses) the SFTP channel for a session. A channel that died with its connection
    /// (reconnect) is reopened here, so callers just ask again.
    async fn fs(&self, session: SessionId) -> KResult<std::sync::Arc<dyn RemoteFs>>;
}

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
