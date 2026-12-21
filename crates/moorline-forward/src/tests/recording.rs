use crate::session::locked;
use async_trait::async_trait;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use moorline_api::{KError, KResult};
use moorline_testkit::FakeSessionManager;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The fake session manager, recording where `direct-tcpip` channels were asked to go,
/// refusing them for [`Self::REFUSED_HOST`], recording `cancel-tcpip-forward` calls and
/// answering them as late as [`Self::delay_cancels`] says.
pub(super) struct RecordingSessions {
    pub(super) fake: Arc<FakeSessionManager>,
    opened: Mutex<Vec<(String, u16)>>,
    cancelled: Mutex<Vec<(String, u16)>>,
    cancel_delay: Mutex<Duration>,
}

impl RecordingSessions {
    pub(super) const REFUSED_HOST: &'static str = "refused.example";

    pub(super) fn new(fake: Arc<FakeSessionManager>) -> Self {
        Self {
            fake,
            opened: Mutex::default(),
            cancelled: Mutex::default(),
            cancel_delay: Mutex::default(),
        }
    }

    /// Every `(host, port)` a `direct-tcpip` channel was asked for, in order.
    pub(super) fn opened(&self) -> Vec<(String, u16)> {
        locked(&self.opened).clone()
    }

    /// Every `(bind address, port)` a remote forward was cancelled for, in order.
    pub(super) fn cancelled(&self) -> Vec<(String, u16)> {
        locked(&self.cancelled).clone()
    }

    /// From now on the server takes `delay` to answer a cancel.
    pub(super) fn delay_cancels(&self, delay: Duration) {
        *locked(&self.cancel_delay) = delay;
    }
}

#[async_trait]
impl SessionManager for RecordingSessions {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        self.fake.connect(host, opts).await
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        self.fake.disconnect(session).await
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.fake.sessions()
    }

    async fn open_shell(&self, session: SessionId, pty: PtyRequest) -> KResult<ShellHandle> {
        self.fake.open_shell(session, pty).await
    }

    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        self.fake.exec(session, req).await
    }

    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        pty: bool,
    ) -> KResult<ExecStream> {
        self.fake.exec_stream(session, command, pty).await
    }

    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        host: String,
        port: u16,
    ) -> KResult<ChannelIo> {
        locked(&self.opened).push((host.clone(), port));
        if host == Self::REFUSED_HOST {
            return Err(KError::Connection(format!("{host}: connection refused")));
        }
        self.fake.open_direct_tcpip(session, host, port).await
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        self.fake.open_subsystem(session, name).await
    }

    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        self.fake
            .request_remote_forward(session, bind_addr, bind_port)
            .await
    }

    async fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()> {
        locked(&self.cancelled).push((bind_addr.clone(), bind_port));
        let delay = *locked(&self.cancel_delay);
        tokio::time::sleep(delay).await;
        self.fake
            .cancel_remote_forward(session, bind_addr, bind_port)
            .await
    }
}
