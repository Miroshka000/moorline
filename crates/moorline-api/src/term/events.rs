/// OSC 133 semantic prompt zones: lets the UI jump between commands and copy one command's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandZone {
    pub prompt_start: i64,
    pub output_start: Option<i64>,
    pub output_end: Option<i64>,
    pub exit_code: Option<i32>,
    /// Command line text if the shell reported it.
    pub command: Option<String>,
}

/// Side effects the model reports to the view (drained by [`super::TerminalModel::take_events`]).
#[derive(Debug, Clone, PartialEq)]
pub enum TermEvent {
    Bell,
    Title(String),
    /// OSC 7 — the SFTP panel follows this.
    WorkingDirectory(String),
    /// OSC 52 write request: the view MUST ask the user before touching the clipboard.
    ClipboardWrite(String),
    /// Alternate screen entered/left (TUI apps like vim, htop, nano).
    AltScreen(bool),
    CommandStarted {
        command: Option<String>,
    },
    CommandFinished {
        exit_code: Option<i32>,
    },
    /// Desktop notification (OSC 9 / OSC 777). The view rate-limits them per terminal.
    Notify {
        title: String,
        body: String,
    },
}
