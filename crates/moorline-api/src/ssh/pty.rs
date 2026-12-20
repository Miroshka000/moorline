use crate::ids::{SessionId, ShellId};
use bytes::Bytes;
use std::collections::BTreeMap;
use tokio::sync::{mpsc, oneshot};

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
