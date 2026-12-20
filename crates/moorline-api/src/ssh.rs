//! Sessions, shells, exec and raw channels. Implemented by `moorline-ssh`
//! (`SshSessionManager`). Consumed by sftp, forward, agent and the UI.

use crate::KResult;
use crate::ids::*;
use async_trait::async_trait;
use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, Default)]
pub struct ConnectOptions {
    /// Reuse an existing healthy session to the same host if there is one (the UI and the agent do).
    pub reuse: bool,
    pub timeout: Option<Duration>,
    /// MCP client whose tool call asked for the connection; `None` = the user. Shown in the
    /// host-key and password questions.
    pub initiator: Option<String>,
}

/// A hold on a live session. Clones share the hold; once the last one is dropped the manager
/// disconnects after the session has been idle for a while. [`SessionManager::disconnect`]
/// ends the session for every holder: their work fails with `KError::Disconnected`.
#[derive(Clone)]
pub struct SessionLease {
    pub id: SessionId,
    _hold: Arc<dyn Any + Send + Sync>,
}

impl SessionLease {
    /// For `SessionManager` implementations: `hold` is dropped when the last clone of this lease is.
    pub fn new(id: SessionId, hold: Arc<dyn Any + Send + Sync>) -> Self {
        Self { id, _hold: hold }
    }
}

impl fmt::Debug for SessionLease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionLease")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone)]
pub struct SessionInfo {
    pub id: SessionId,
    pub host: HostId,
    pub state: crate::event::SessionState,
    pub server_version: Option<String>,
    pub remote_os: Option<String>,
    pub connected_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone)]
pub struct PtyRequest {
    /// `TERM` value. Default `xterm-256color`; `moorline` terminfo later.
    pub term: String,
    pub cols: u16,
    pub rows: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
    pub env: BTreeMap<String, String>,
}

#[derive(Debug)]
pub enum ShellInput {
    Data(Bytes),
    Resize {
        cols: u16,
        rows: u16,
        pixel_width: u16,
        pixel_height: u16,
    },
    /// Close stdin / send EOF.
    Eof,
}

/// Live interactive shell. Dropping `input` closes the channel.
pub struct ShellHandle {
    pub id: ShellId,
    /// `None` for a local shell from `LocalShellSpawner`.
    pub session: Option<SessionId>,
    pub input: mpsc::Sender<ShellInput>,
    /// Raw bytes from the remote pty (stdout+stderr merged as on a real tty).
    pub output: mpsc::Receiver<Bytes>,
    /// Exit code; `None` when the shell ended without one (signal, lost connection).
    pub exit: oneshot::Receiver<Option<i32>>,
}

/// A one-shot command. Every value is put into the command line by [`crate::shell`].
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecRequest {
    pub command: String,
    /// Run in this directory: `cd -- <quoted cwd> && …`.
    pub cwd: Option<String>,
    /// Exported before the command (names checked by `shell::env_name`, values quoted), because
    /// sshd usually ignores SSH `env` requests.
    pub env: BTreeMap<String, String>,
    /// Bytes written to stdin, then EOF.
    pub stdin: Option<String>,
    /// On timeout the remote process group is killed and the call fails with `KError::Timeout`.
    pub timeout_secs: Option<u64>,
    /// Allocate a pty (needed by some sudo configs). Default false.
    pub pty: bool,
    /// Cap captured output per stream; the rest is dropped and `truncated` set.
    pub max_output_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecOutput {
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub duration_ms: u64,
}

/// Control over a command started with [`SessionManager::exec_stream`].
#[async_trait]
pub trait RemoteProcess: Send + Sync {
    /// Kill the remote process group: SIGTERM, then SIGKILL after a short grace period.
    /// Idempotent. Closing the channel alone does not stop a command that has no pty.
    async fn kill(&self) -> KResult<()>;
}

/// Streaming exec, for long jobs and for piping between hosts (docker save | docker load).
pub struct ExecStream {
    pub stdin: Pin<Box<dyn AsyncWrite + Send>>,
    pub stdout: Pin<Box<dyn AsyncRead + Send>>,
    pub stderr: Pin<Box<dyn AsyncRead + Send>>,
    pub exit: oneshot::Receiver<Option<i32>>,
    pub process: Arc<dyn RemoteProcess>,
}

/// A raw bidirectional SSH channel (direct-tcpip, subsystem).
pub type ChannelIo = Pin<Box<dyn ChannelStream>>;
pub trait ChannelStream: AsyncRead + AsyncWrite + Send {}
impl<T: AsyncRead + AsyncWrite + Send> ChannelStream for T {}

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
/// `Interaction::confirm_agent_signature` before each signature where agents can run commands
/// on the host (everywhere if `AgentSettings::confirm_all_agent_signatures`).
#[async_trait]
pub trait SessionManager: Send + Sync + 'static {
    /// The session stays up while any lease is alive.
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease>;
    /// End the session now for every holder (the user pressed Disconnect).
    async fn disconnect(&self, session: SessionId) -> KResult<()>;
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

/// Incoming connections for a `tcpip-forward` request.
pub struct RemoteForwardListener {
    /// Port actually bound on the server (differs from request when 0 was asked).
    pub bound_port: u16,
    pub incoming: mpsc::Receiver<IncomingForward>,
}

pub struct IncomingForward {
    pub originator: String,
    pub originator_port: u16,
    pub io: ChannelIo,
}
