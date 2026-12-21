//! [`SshSessionManager`]: sessions with leases, idle disconnect and reconnect, and the
//! `SessionManager` calls on top of them.

mod backoff;
mod connecting;
mod entry;
mod inner;
mod lease;
mod supervisor;

pub(crate) use lease::Hold;
#[cfg(test)]
pub(crate) use lease::test_hold;

use crate::options::SshDeps;
use crate::{channels, exec, shell};
use async_trait::async_trait;
use inner::Inner;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use moorline_api::{KError, KResult};
use std::fmt;
use std::sync::Arc;

/// `SessionManager` on russh. Built once by `moorline-core` with [`SshDeps`]; the only holder
/// of `SecretSource`.
pub struct SshSessionManager {
    inner: Arc<Inner>,
}

impl SshSessionManager {
    /// A manager without sessions; nothing connects until `connect`.
    pub fn new(deps: SshDeps) -> Self {
        Self {
            inner: Arc::new(Inner::new(deps)),
        }
    }
}

impl fmt::Debug for SshSessionManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshSessionManager")
            .field("sessions", &self.inner.sessions().len())
            .field("options", &self.inner.deps.options)
            .finish()
    }
}

impl Drop for SshSessionManager {
    fn drop(&mut self) {
        self.inner.end_all();
    }
}

#[async_trait]
impl SessionManager for SshSessionManager {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        self.inner.connect(host, opts).await
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        if self.inner.end(session, None) || self.inner.has_ended(session) {
            Ok(())
        } else {
            Err(KError::NotFound(format!("session {session}")))
        }
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.inner.sessions()
    }

    async fn open_shell(&self, session: SessionId, pty: PtyRequest) -> KResult<ShellHandle> {
        let (entry, connection) = self.inner.live(session)?;
        let events = self.inner.deps.events.clone();
        shell::open_shell(&connection, session, pty, events, entry.hold()).await
    }

    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        let (entry, connection) = self.inner.live(session)?;
        let _hold = entry.hold();
        exec::exec(&connection, &req).await
    }

    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        pty: bool,
    ) -> KResult<ExecStream> {
        let (entry, connection) = self.inner.live(session)?;
        exec::exec_stream(&connection, &command, pty, entry.hold()).await
    }

    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        host: String,
        port: u16,
    ) -> KResult<ChannelIo> {
        let (entry, connection) = self.inner.live(session)?;
        channels::direct_tcpip(&connection, host, port, entry.hold()).await
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        let (entry, connection) = self.inner.live(session)?;
        channels::subsystem(&connection, name, entry.hold()).await
    }

    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        let (entry, connection) = self.inner.live(session)?;
        channels::remote_forward(&connection, bind_addr, bind_port, entry.hold()).await
    }

    async fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()> {
        let (_, connection) = self.inner.live(session)?;
        channels::cancel_remote_forward(&connection, bind_addr, bind_port).await
    }
}
