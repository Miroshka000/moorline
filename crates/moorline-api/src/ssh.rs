//! Sessions, shells, exec and raw channels. Implemented by `moorline-ssh`
//! (`SshSessionManager`). Consumed by sftp, forward, agent and the UI.

use crate::KResult;
use crate::ids::*;
use async_trait::async_trait;
use bytes::Bytes;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::pin::Pin;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone, Default)]
pub struct ConnectOptions {
    /// Reuse an existing healthy session to the same host if there is one (default true in UI).
    pub reuse: bool,
    pub timeout: Option<Duration>,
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
    pub session: SessionId,
    pub input: mpsc::Sender<ShellInput>,
    /// Raw bytes from the remote pty (stdout+stderr merged as on a real tty).
    pub output: mpsc::Receiver<Bytes>,
    pub exit: oneshot::Receiver<Option<u32>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecRequest {
    pub command: String,
    /// Run in this directory (`cd -- <cwd> && ...`).
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    /// Bytes written to stdin, then EOF.
    pub stdin: Option<String>,
    pub timeout_secs: Option<u64>,
    /// Allocate a pty (needed by some sudo configs). Default false.
    pub pty: bool,
    /// Cap captured output per stream; the rest is dropped and `truncated` set.
    pub max_output_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecOutput {
    pub exit_code: Option<u32>,
    pub signal: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
    pub duration_ms: u64,
}

/// Streaming exec, for long jobs and for piping between hosts (docker save | docker load).
pub struct ExecStream {
    pub stdin: Pin<Box<dyn AsyncWrite + Send>>,
    pub stdout: Pin<Box<dyn AsyncRead + Send>>,
    pub stderr: Pin<Box<dyn AsyncRead + Send>>,
    pub exit: oneshot::Receiver<Option<u32>>,
}

/// A raw bidirectional SSH channel (direct-tcpip, subsystem).
pub type ChannelIo = Pin<Box<dyn ChannelStream>>;
pub trait ChannelStream: AsyncRead + AsyncWrite + Send {}
impl<T: AsyncRead + AsyncWrite + Send> ChannelStream for T {}

/// Live SSH sessions and their channels.
///
/// Agent forwarding: only `open_shell` channels request it (when `Host::agent_forwarding`);
/// exec, subsystem and direct-tcpip channels never do. `moorline-ssh` serves the forwarded agent
/// channel itself — keys from the vault, or proxied to the system agent / Pageant — and asks
/// `Interaction::confirm_agent_signature` before each signature where agents can run commands
/// on the host (everywhere if `AgentSettings::confirm_all_agent_signatures`).
#[async_trait]
pub trait SessionManager: Send + Sync + 'static {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionId>;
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

    fn subscribe(&self) -> tokio::sync::broadcast::Receiver<crate::event::CoreEvent>;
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
