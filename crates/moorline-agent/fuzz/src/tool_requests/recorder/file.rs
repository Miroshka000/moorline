use super::{Log, Touch};
use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::ids::HostId;
use moorline_api::sftp::{FileEntry, RemoteFs};
use std::sync::Arc;

/// One host's file system: reads are looks, everything else a change.
pub(super) struct File {
    inner: Arc<dyn RemoteFs>,
    host: Option<HostId>,
    log: Log,
}

impl File {
    pub(super) fn new(inner: Arc<dyn RemoteFs>, host: Option<HostId>, log: Log) -> Self {
        Self { inner, host, log }
    }

    fn look(&self) {
        self.log.push(Touch::Look(self.host));
    }

    fn change(&self, what: &'static str) {
        let host = self.host;
        self.log.push(Touch::Change { host, what });
    }
}

#[async_trait]
impl RemoteFs for File {
    async fn canonicalize(&self, path: &str) -> KResult<String> {
        self.look();
        self.inner.canonicalize(path).await
    }

    async fn home_dir(&self) -> KResult<String> {
        self.look();
        self.inner.home_dir().await
    }

    async fn list(&self, path: &str) -> KResult<Vec<FileEntry>> {
        self.look();
        self.inner.list(path).await
    }

    async fn stat(&self, path: &str) -> KResult<FileEntry> {
        self.look();
        self.inner.stat(path).await
    }

    async fn read_range(&self, path: &str, offset: u64, len: u64) -> KResult<Bytes> {
        self.look();
        self.inner.read_range(path, offset, len).await
    }

    async fn write_file(
        &self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<String>,
    ) -> KResult<()> {
        self.change("write");
        self.inner.write_file(path, data, mode, expect_sha256).await
    }

    async fn mkdir(&self, path: &str, recursive: bool) -> KResult<()> {
        self.change("mkdir");
        self.inner.mkdir(path, recursive).await
    }

    async fn remove(&self, path: &str, recursive: bool) -> KResult<()> {
        self.change("remove");
        self.inner.remove(path, recursive).await
    }

    async fn rename(&self, from: &str, to: &str) -> KResult<()> {
        self.change("rename");
        self.inner.rename(from, to).await
    }

    async fn chmod(&self, path: &str, mode: u32) -> KResult<()> {
        self.change("chmod");
        self.inner.chmod(path, mode).await
    }

    async fn symlink(&self, target: &str, link: &str) -> KResult<()> {
        self.change("symlink");
        self.inner.symlink(target, link).await
    }
}
