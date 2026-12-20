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
    /// Files dropped on the terminal; [`DropTarget`] says what the app has to do with them.
    FilesDropped {
        paths: Vec<PathBuf>,
        target: DropTarget,
    },
}

/// Where files were dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropTarget {
    /// A remote shell: upload the files into `cwd` (OSC 7; `None` when the shell never said)
    /// on `session`.
    Remote {
        session: SessionId,
        cwd: Option<String>,
    },
    /// A local shell: the view has already typed their quoted paths into it, there is nothing
    /// to upload. `cwd` is the shell's directory from OSC 7.
    Local { cwd: Option<String> },
}
