use super::{Log, Touch};
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use std::sync::Arc;

/// Logs connections, commands and channels, then passes them on.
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
        self.log.opened(lease.id, host);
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
