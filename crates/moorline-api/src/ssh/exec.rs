use crate::KResult;
use crate::shell::{EnvName, RemotePath};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::pin::Pin;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::oneshot;

/// A one-shot command. Every value is put into the command line by [`crate::shell`].
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecRequest {
    pub command: String,
    /// Run in this directory: `cd -- <quoted cwd> && …`.
    pub cwd: Option<RemotePath>,
    /// Exported before the command (values quoted), because sshd usually ignores SSH `env`
    /// requests.
    pub env: BTreeMap<EnvName, String>,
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

/// Control over a command started with [`super::SessionManager::exec_stream`].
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
