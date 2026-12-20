use super::FakeSessionManager;
use super::session_manager::unknown;
use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use tokio::io::DuplexStream;

impl FakeSessionManager {
    /// A connection arrives on the remote forward `bind_addr:bind_port` of `session`; returns
    /// the far end (what the remote client would write to and read from).
    pub async fn connect_remote_forward(
        &self,
        session: SessionId,
        bind_addr: &str,
        bind_port: u16,
    ) -> KResult<DuplexStream> {
        self.inner
            .connect_remote_forward(session, bind_addr.to_owned(), bind_port)
            .await
    }
}

#[async_trait]
impl SessionManager for FakeSessionManager {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        self.inner.connect(host, opts).await
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        if self.inner.end(session, None).is_some() {
            return Ok(());
        }
        // Ending an ended session again is fine; an unknown one is not.
        if locked(&self.inner.state).closed.contains(&session) {
            Ok(())
        } else {
            Err(unknown(session))
        }
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        let mut sessions: Vec<SessionInfo> = locked(&self.inner.state)
            .sessions
            .values()
            .map(|session| session.info.clone())
            .collect();
        sessions.sort_by_key(|info| (info.connected_at, info.id));
        sessions
    }

    async fn open_shell(&self, session: SessionId, _pty: PtyRequest) -> KResult<ShellHandle> {
        self.inner.open_shell(session)
    }

    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        self.inner.exec(session, req).await
    }

    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        _pty: bool,
    ) -> KResult<ExecStream> {
        self.inner.exec_stream(session, &command)
    }

    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        _host: String,
        _port: u16,
    ) -> KResult<ChannelIo> {
        self.inner.open_direct_tcpip(session)
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        self.inner.live(session)?;
        Err(moorline_api::KError::Unsupported(format!(
            "fake sessions have no `{name}` subsystem"
        )))
    }

    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        self.inner
            .request_remote_forward(session, bind_addr, bind_port)
    }

    async fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()> {
        self.inner
            .cancel_remote_forward(session, bind_addr, bind_port)
    }
}
