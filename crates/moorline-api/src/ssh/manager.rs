use super::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, ShellHandle,
};
use crate::KResult;
use crate::ids::{HostId, SessionId};
use async_trait::async_trait;

/// Live SSH sessions and their channels.
///
/// Reconnect: after the connection drops the manager reconnects under the same `SessionId`
/// (`Reconnecting` → `Connected`). Every channel of the old connection is gone — shells end with
/// `exit = None`, streams reach EOF, calls fail with `KError::Disconnected` — and consumers reopen
/// what they need on `SessionState::Connected`.
///
/// Agent forwarding: only `open_shell` channels request it (when `Host::agent_forwarding`);
/// exec, subsystem and direct-tcpip channels never do. `moorline-ssh` serves the forwarded agent
/// channel itself — keys from the vault, or proxied to the system agent / Pageant — and asks
/// `Interaction::confirm_agent_signature` before each signature when
/// `AgentSettings::signature_needs_confirmation` says so. sshd shares one agent socket per
/// connection: once a shell asked for forwarding, every later session of that connection sees it,
/// so agent calls on such hosts need a connection of their own (security finding I5-03).
#[async_trait]
pub trait SessionManager: Send + Sync + 'static {
    /// The session stays up while any lease is alive.
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease>;
    /// End the session now for every holder (the user pressed Disconnect).
    async fn disconnect(&self, session: SessionId) -> KResult<()>;
    /// Live sessions by `connected_at`, then id. A session `connect` returned stays listed until
    /// its `SessionState::Disconnected`, also while it is `Reconnecting`.
    fn sessions(&self) -> Vec<SessionInfo>;

    async fn open_shell(&self, session: SessionId, pty: PtyRequest) -> KResult<ShellHandle>;
    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput>;
    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        pty: bool,
    ) -> KResult<ExecStream>;

    /// `direct-tcpip` channel to `host:port` as seen from the remote side.
    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        host: String,
        port: u16,
    ) -> KResult<ChannelIo>;
    /// Raw subsystem channel (used by `moorline-sftp` for "sftp").
    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo>;

    /// Remote forwarding needs the session to accept incoming `forwarded-tcpip` channels.
    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener>;
    async fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()>;
}
