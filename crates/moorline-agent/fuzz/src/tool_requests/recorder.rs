//! Recording wrappers around the testkit's backends: every call the agent makes goes into one
//! log, with the host it lands on, before it is passed on. Transfers that touch this machine are
//! logged and never started, so a policy hole cannot make the fuzzer write local files.

use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::forward::{ForwardInfo, ForwardManager, ForwardSpec};
use moorline_api::ids::{ForwardId, HostId, SessionId, TransferId};
use moorline_api::sftp::{
    Endpoint, FileEntry, RemoteFs, RemoteFsFactory, TransferEngine, TransferProgress, TransferSpec,
};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use moorline_api::{KError, KResult};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// What reached a backend.
#[derive(Debug, Clone)]
pub enum Touch {
    /// A connection or an SFTP read: changes nothing.
    Look(Option<HostId>),
    /// A command line as the agent built it.
    Command {
        host: Option<HostId>,
        line: String,
    },
    /// A file written, moved or removed; a forward, shell or channel opened or closed.
    Change {
        host: Option<HostId>,
        what: &'static str,
    },
    Transfer {
        spec: TransferSpec,
    },
}

impl Touch {
    /// Where it acts (a transfer: its destination).
    pub fn host(&self) -> Option<HostId> {
        match self {
            Touch::Look(host) | Touch::Command { host, .. } | Touch::Change { host, .. } => *host,
            Touch::Transfer { spec } => remote_host(&spec.destination),
        }
    }

    /// Every host it reaches.
    pub fn hosts(&self) -> Vec<HostId> {
        match self {
            Touch::Transfer { spec } => [&spec.source, &spec.destination]
                .into_iter()
                .filter_map(remote_host)
                .collect(),
            other => other.host().into_iter().collect(),
        }
    }

    /// It runs or changes something.
    pub fn acts(&self) -> bool {
        !matches!(self, Touch::Look(_))
    }
}

fn remote_host(end: &Endpoint) -> Option<HostId> {
    match end {
        Endpoint::Remote { host, .. } => Some(*host),
        Endpoint::Local { .. } => None,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The shared log, and which host each session belongs to.
#[derive(Clone, Default)]
pub struct Log {
    touches: Arc<Mutex<Vec<Touch>>>,
    sessions: Arc<Mutex<HashMap<SessionId, HostId>>>,
}

impl Log {
    fn push(&self, touch: Touch) {
        lock(&self.touches).push(touch);
    }

    fn host(&self, session: SessionId) -> Option<HostId> {
        lock(&self.sessions).get(&session).copied()
    }

    pub fn count(&self) -> usize {
        lock(&self.touches).len()
    }

    /// Everything logged after the first `start` entries.
    pub fn since(&self, start: usize) -> Vec<Touch> {
        lock(&self.touches)
            .get(start..)
            .unwrap_or_default()
            .to_vec()
    }
}

pub struct Sessions {
    inner: Arc<dyn SessionManager>,
    log: Log,
}

impl Sessions {
    pub fn new(inner: Arc<dyn SessionManager>, log: Log) -> Self {
        Self { inner, log }
    }

    fn change(&self, session: SessionId, what: &'static str) {
        let host = self.log.host(session);
        self.log.push(Touch::Change { host, what });
    }

    fn command(&self, session: SessionId, line: &str) {
        let host = self.log.host(session);
        let line = line.to_owned();
        self.log.push(Touch::Command { host, line });
    }
}

#[async_trait]
impl SessionManager for Sessions {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        self.log.push(Touch::Look(Some(host)));
        let lease = self.inner.connect(host, opts).await?;
        lock(&self.log.sessions).insert(lease.id, host);
        Ok(lease)
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        self.inner.disconnect(session).await
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.inner.sessions()
    }

    async fn open_shell(&self, session: SessionId, pty: PtyRequest) -> KResult<ShellHandle> {
        self.change(session, "shell");
        self.inner.open_shell(session, pty).await
    }

    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        self.command(session, &req.command);
        self.inner.exec(session, req).await
    }

    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        pty: bool,
    ) -> KResult<ExecStream> {
        self.command(session, &command);
        self.inner.exec_stream(session, command, pty).await
    }

    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        host: String,
        port: u16,
    ) -> KResult<ChannelIo> {
        self.change(session, "direct-tcpip");
        self.inner.open_direct_tcpip(session, host, port).await
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        self.log.push(Touch::Look(self.log.host(session)));
        self.inner.open_subsystem(session, name).await
    }

    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        self.change(session, "remote forward");
        self.inner
            .request_remote_forward(session, bind_addr, bind_port)
            .await
    }

    async fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()> {
        self.change(session, "remote forward cancelled");
        self.inner
            .cancel_remote_forward(session, bind_addr, bind_port)
            .await
    }
}

pub struct Files {
    inner: Arc<dyn RemoteFsFactory>,
    log: Log,
}

impl Files {
    pub fn new(inner: Arc<dyn RemoteFsFactory>, log: Log) -> Self {
        Self { inner, log }
    }
}

#[async_trait]
impl RemoteFsFactory for Files {
    async fn fs(&self, session: SessionId) -> KResult<Arc<dyn RemoteFs>> {
        let inner = self.inner.fs(session).await?;
        Ok(Arc::new(File {
            inner,
            host: self.log.host(session),
            log: self.log.clone(),
        }))
    }
}

/// One host's file system.
struct File {
    inner: Arc<dyn RemoteFs>,
    host: Option<HostId>,
    log: Log,
}

impl File {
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

pub struct Transfers {
    inner: Arc<dyn TransferEngine>,
    log: Log,
}

impl Transfers {
    pub fn new(inner: Arc<dyn TransferEngine>, log: Log) -> Self {
        Self { inner, log }
    }
}

#[async_trait]
impl TransferEngine for Transfers {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId> {
        let local = remote_host(&spec.source).is_none() || remote_host(&spec.destination).is_none();
        self.log.push(Touch::Transfer { spec: spec.clone() });
        if local {
            return Err(KError::Internal(
                "the fuzz harness never copies files of this machine".to_owned(),
            ));
        }
        self.inner.start(spec).await
    }

    async fn pause(&self, id: TransferId) -> KResult<()> {
        self.inner.pause(id).await
    }

    async fn resume(&self, id: TransferId) -> KResult<()> {
        self.inner.resume(id).await
    }

    async fn cancel(&self, id: TransferId) -> KResult<()> {
        self.inner.cancel(id).await
    }

    fn status(&self, id: TransferId) -> Option<TransferProgress> {
        self.inner.status(id)
    }

    fn list(&self) -> Vec<TransferProgress> {
        self.inner.list()
    }
}

pub struct Forwards {
    inner: Arc<dyn ForwardManager>,
    log: Log,
}

impl Forwards {
    pub fn new(inner: Arc<dyn ForwardManager>, log: Log) -> Self {
        Self { inner, log }
    }
}

#[async_trait]
impl ForwardManager for Forwards {
    async fn open(&self, spec: ForwardSpec) -> KResult<ForwardId> {
        let host = Some(spec.host);
        self.log.push(Touch::Change {
            host,
            what: "forward",
        });
        self.inner.open(spec).await
    }

    async fn close(&self, id: ForwardId) -> KResult<()> {
        let host = self
            .inner
            .list()
            .into_iter()
            .find(|forward| forward.id == id)
            .map(|forward| forward.spec.host);
        self.log.push(Touch::Change {
            host,
            what: "forward closed",
        });
        self.inner.close(id).await
    }

    fn list(&self) -> Vec<ForwardInfo> {
        self.inner.list()
    }
}
