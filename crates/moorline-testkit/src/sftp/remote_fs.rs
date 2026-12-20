use super::FakeFsWorld;
use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::sftp::{FileEntry, RemoteFs, RemoteFsFactory};
use moorline_api::ssh::SessionManager;
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use std::sync::Arc;

/// [`RemoteFs`] over the in-memory tree of one fake host. `stat` does not follow a final
/// symlink; recursive `remove` never follows symlinks; writes are atomic by construction.
pub struct FakeRemoteFs {
    world: FakeFsWorld,
    host: HostId,
    user: String,
}

impl FakeRemoteFs {
    pub fn new(world: FakeFsWorld, host: HostId, user: &str) -> Self {
        Self {
            world,
            host,
            user: user.to_owned(),
        }
    }
}

#[async_trait]
impl RemoteFs for FakeRemoteFs {
    async fn canonicalize(&self, path: &str) -> KResult<String> {
        self.world
            .with_tree(self.host, |tree| tree.canonicalize(path))
    }

    async fn home_dir(&self) -> KResult<String> {
        Ok(format!("/home/{}", self.user))
    }

    async fn list(&self, path: &str) -> KResult<Vec<FileEntry>> {
        self.world.with_tree(self.host, |tree| tree.list(path))
    }

    async fn stat(&self, path: &str) -> KResult<FileEntry> {
        self.world.with_tree(self.host, |tree| tree.stat(path))
    }

    async fn read_range(&self, path: &str, offset: u64, len: u64) -> KResult<Bytes> {
        let data = self.world.with_tree(self.host, |tree| tree.read(path))?;
        let start = usize::try_from(offset)
            .unwrap_or(usize::MAX)
            .min(data.len());
        let end = start
            .saturating_add(usize::try_from(len).unwrap_or(usize::MAX))
            .min(data.len());
        Ok(data.slice(start..end))
    }

    async fn write_file(
        &self,
        path: &str,
        data: Bytes,
        mode: Option<u32>,
        expect_sha256: Option<String>,
    ) -> KResult<()> {
        let user = self.user.clone();
        self.world.with_tree(self.host, |tree| {
            tree.write(path, data, mode, expect_sha256.as_deref(), &user)
        })
    }

    async fn mkdir(&self, path: &str, recursive: bool) -> KResult<()> {
        self.world
            .with_tree(self.host, |tree| tree.mkdir(path, recursive, &self.user))
    }

    async fn remove(&self, path: &str, recursive: bool) -> KResult<()> {
        self.world
            .with_tree(self.host, |tree| tree.remove(path, recursive))
    }

    async fn rename(&self, from: &str, to: &str) -> KResult<()> {
        self.world
            .with_tree(self.host, |tree| tree.rename(from, to))
    }

    async fn chmod(&self, path: &str, mode: u32) -> KResult<()> {
        self.world
            .with_tree(self.host, |tree| tree.chmod(path, mode))
    }

    async fn symlink(&self, target: &str, link: &str) -> KResult<()> {
        self.world
            .with_tree(self.host, |tree| tree.symlink(target, link, &self.user))
    }
}

/// [`RemoteFsFactory`] that maps a session to its host's tree in a [`FakeFsWorld`].
pub struct FakeRemoteFsFactory {
    sessions: Arc<dyn SessionManager>,
    hosts: Arc<dyn HostStore>,
    world: FakeFsWorld,
}

impl FakeRemoteFsFactory {
    pub fn new(
        sessions: Arc<dyn SessionManager>,
        hosts: Arc<dyn HostStore>,
        world: FakeFsWorld,
    ) -> Self {
        Self {
            sessions,
            hosts,
            world,
        }
    }
}

#[async_trait]
impl RemoteFsFactory for FakeRemoteFsFactory {
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>> {
        let info = self
            .sessions
            .sessions()
            .into_iter()
            .find(|info| info.id == session)
            .ok_or_else(|| KError::NotFound(format!("session {session}")))?;
        if info.state != SessionState::Connected {
            return Err(KError::Disconnected);
        }
        let host = self.hosts.host(info.host).await?;
        self.world.ensure_host(&host);
        Ok(Arc::new(FakeRemoteFs::new(
            self.world.clone(),
            host.id,
            &host.username,
        )))
    }
}
