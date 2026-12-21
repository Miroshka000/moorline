//! `SessionManager` for [`TestenvSessions`]: `connect` and `open_subsystem` do real work, the
//! rest is not needed by the sftp tests.

use super::{TestenvSessions, connection_error};
use async_trait::async_trait;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use moorline_api::{KError, KResult};
use russh::ChannelMsg;
use std::sync::PoisonError;
use std::sync::atomic::Ordering;

#[async_trait]
impl SessionManager for TestenvSessions {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        self.connects.fetch_add(1, Ordering::SeqCst);
        if self.offline.load(Ordering::SeqCst) {
            return Err(KError::Connection("the network is down (test)".to_owned()));
        }
        if opts.reuse {
            let existing = self
                .sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .find(|live| live.info.host == host)
                .cloned();
            if let Some(live) = existing {
                return Ok(self.lease(&live));
            }
        }
        let server = self
            .hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&host)
            .copied()
            .ok_or_else(|| KError::NotFound(format!("host {host}")))?;
        let live = self.open(host, server).await?;
        let lease = self.lease(&live);
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(live.info.id, live);
        Ok(lease)
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        let live = self
            .sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session);
        if let Some(live) = live {
            live.cut.cut();
        }
        Ok(())
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .map(|live| live.info.clone())
            .collect()
    }

    async fn open_shell(&self, _session: SessionId, _pty: PtyRequest) -> KResult<ShellHandle> {
        Err(KError::Unsupported("shells in the sftp tests".to_owned()))
    }

    async fn exec(&self, _session: SessionId, _req: ExecRequest) -> KResult<ExecOutput> {
        Err(KError::Unsupported("exec in the sftp tests".to_owned()))
    }

    async fn exec_stream(
        &self,
        _session: SessionId,
        _command: String,
        _pty: bool,
    ) -> KResult<ExecStream> {
        Err(KError::Unsupported("exec in the sftp tests".to_owned()))
    }

    async fn open_direct_tcpip(
        &self,
        _session: SessionId,
        _host: String,
        _port: u16,
    ) -> KResult<ChannelIo> {
        Err(KError::Unsupported(
            "direct-tcpip in the sftp tests".to_owned(),
        ))
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        let live = self.live(session)?;
        let mut channel = live
            .handle
            .channel_open_session()
            .await
            .map_err(connection_error)?;
        channel
            .request_subsystem(true, name)
            .await
            .map_err(connection_error)?;
        loop {
            match channel.wait().await {
                Some(ChannelMsg::Success) => break,
                Some(ChannelMsg::Failure) | None => {
                    return Err(KError::Remote(format!(
                        "the server refused the `{name}` subsystem"
                    )));
                }
                Some(_) => {}
            }
        }
        Ok(Box::pin(channel.into_stream()))
    }

    async fn request_remote_forward(
        &self,
        _session: SessionId,
        _bind_addr: String,
        _bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        Err(KError::Unsupported(
            "forwarding in the sftp tests".to_owned(),
        ))
    }

    async fn cancel_remote_forward(
        &self,
        _session: SessionId,
        _bind_addr: String,
        _bind_port: u16,
    ) -> KResult<()> {
        Err(KError::Unsupported(
            "forwarding in the sftp tests".to_owned(),
        ))
    }
}
