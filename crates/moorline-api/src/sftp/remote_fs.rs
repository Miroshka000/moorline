use super::FileEntry;
use crate::KResult;
use crate::ids::SessionId;
use async_trait::async_trait;
use bytes::Bytes;
use std::sync::Arc;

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
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>>;
}
