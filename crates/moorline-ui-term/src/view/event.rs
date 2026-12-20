use moorline_api::ids::SessionId;
use std::path::PathBuf;

/// Where the shell of a view is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellState {
    /// Connecting to the host or starting the shell.
    Starting,
    Running,
    /// The connection dropped; the shell reopens when the session is back.
    Reconnecting,
    /// The shell ended; `code` is `None` without an exit status (signal, lost connection).
    Exited {
        code: Option<i32>,
    },
    /// The shell could not be started.
    Failed {
        message: String,
    },
}

impl ShellState {
    /// Whether keys reach a shell.
    pub fn is_running(&self) -> bool {
        *self == ShellState::Running
    }
}

/// What a terminal view tells the app ([`gpui::EventEmitter`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    /// The title the remote set (OSC 0/2). Remote text: show it as such.
    TitleChanged(String),
    /// The shell's directory (OSC 7); the SFTP panel follows it.
    WorkingDirectoryChanged(String),
    StateChanged(ShellState),
    Bell,
    /// A notification the remote asked for, after rate limiting and escaping. The view has
    /// already shown it as a system notification if the window was not active.
    Notified {
        title: String,
        body: String,
    },
    /// A command finished (OSC 133), for badges on background tabs.
    CommandFinished {
        exit_code: Option<i32>,
    },
    /// Files dropped on a remote terminal: upload them into `cwd` on `session`.
    FilesDropped {
        paths: Vec<PathBuf>,
        session: SessionId,
        cwd: Option<String>,
    },
}
