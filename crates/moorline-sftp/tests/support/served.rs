//! [`ServedSessions`]: the testkit's `FakeSessionManager` (leases, reconnects under the same id,
//! events) whose `sftp` subsystem is served by in-memory servers, one per host.

use super::cuttable::{Cut, Cuttable};
use super::memory::MemoryServer;
use async_trait::async_trait;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use moorline_api::{KError, KResult};
use moorline_testkit::FakeSessionManager;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Bytes in flight in each direction of a served channel, like an SSH window.
const CHANNEL_BUFFER: usize = 1024 * 1024;

pub struct ServedSessions {
    inner: Arc<FakeSessionManager>,
    servers: Mutex<HashMap<HostId, MemoryServer>>,
    cuts: Mutex<HashMap<SessionId, Vec<Cut>>>,
    connects: AtomicUsize,
    channels: AtomicUsize,
}

impl ServedSessions {
    pub fn new(inner: Arc<FakeSessionManager>) -> Self {
        Self {
            inner,
            servers: Mutex::new(HashMap::new()),
            cuts: Mutex::new(HashMap::new()),
            connects: AtomicUsize::new(0),
            channels: AtomicUsize::new(0),
        }
    }

    /// The server behind `host` (made on first use).
    pub fn server(&self, host: HostId) -> MemoryServer {
        let mut servers = self.servers.lock().unwrap_or_else(PoisonError::into_inner);
        servers
            .entry(host)
            .or_insert_with(|| MemoryServer::new("tester"))
            .clone()
    }

    /// Puts `server` behind `host` (before the first connection to it).
    pub fn set_server(&self, host: HostId, server: MemoryServer) {
        self.servers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(host, server);
    }

    /// `connect` calls so far.
    pub fn connects(&self) -> usize {
        self.connects.load(Ordering::SeqCst)
    }

    /// SFTP channels opened so far.
    pub fn channels(&self) -> usize {
        self.channels.load(Ordering::SeqCst)
    }

    fn cut_channels(&self, session: SessionId) {
        let cuts = self
            .cuts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session)
            .unwrap_or_default();
        for cut in cuts {
            cut.cut();
        }
    }

    /// The connection drops and comes back under the same id; its channels end.
    pub fn drop_connection(&self, session: SessionId) -> KResult<()> {
        self.cut_channels(session);
        self.inner.drop_connection(session)
    }

    /// Every connection to `host` that is open now hangs: its channels stay open, but nothing
    /// arrives on them any more. Channels opened later work.
    pub fn freeze_host_connections(&self, host: HostId) {
        let cuts = self.cuts.lock().unwrap_or_else(PoisonError::into_inner);
        for info in self.inner.sessions() {
            if info.host == host {
                cuts.get(&info.id)
                    .into_iter()
                    .flatten()
                    .for_each(Cut::freeze);
            }
        }
    }

    /// Every connection to `host` drops and comes back (transfer connections included).
    pub fn drop_host_connections(&self, host: HostId) {
        for info in self.inner.sessions() {
            if info.host == host {
                let _gone_already_is_fine = self.drop_connection(info.id);
            }
        }
    }
}

#[async_trait]
impl SessionManager for ServedSessions {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        self.connects.fetch_add(1, Ordering::SeqCst);
        self.inner.connect(host, opts).await
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        self.cut_channels(session);
        self.inner.disconnect(session).await
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.inner.sessions()
    }

    async fn open_shell(&self, session: SessionId, pty: PtyRequest) -> KResult<ShellHandle> {
        self.inner.open_shell(session, pty).await
    }

    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        self.inner.exec(session, req).await
    }

    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        pty: bool,
    ) -> KResult<ExecStream> {
        self.inner.exec_stream(session, command, pty).await
    }

    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        host: String,
        port: u16,
    ) -> KResult<ChannelIo> {
        self.inner.open_direct_tcpip(session, host, port).await
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        if name != "sftp" {
            return Err(KError::Unsupported(format!("no `{name}` subsystem here")));
        }
        let info = self
            .inner
            .sessions()
            .into_iter()
            .find(|info| info.id == session)
            .ok_or_else(|| KError::NotFound(format!("session {session}")))?;
        if info.state != SessionState::Connected {
            return Err(KError::Disconnected);
        }
        let (client, server_end) = tokio::io::duplex(CHANNEL_BUFFER);
        self.server(info.host).serve(server_end).await;
        let (client, cut) = Cuttable::new(client);
        self.cuts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(session)
            .or_default()
            .push(cut);
        self.channels.fetch_add(1, Ordering::SeqCst);
        Ok(Box::pin(client))
    }

    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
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
        self.inner
            .cancel_remote_forward(session, bind_addr, bind_port)
            .await
    }
}
