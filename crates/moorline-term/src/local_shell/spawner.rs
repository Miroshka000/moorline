use super::command::launch;
use super::session;
use async_trait::async_trait;
use moorline_api::ssh::{PtyRequest, ShellHandle};
use moorline_api::term::LocalShellSpawner;
use moorline_api::{KError, KResult};

/// [`LocalShellSpawner`] on portable-pty.
///
/// `program` is a path to an executable or a command line (`wsl.exe -d Ubuntu`, `bash -l`);
/// without it the user's shell starts (Unix: the login shell; Windows: PowerShell 7, then
/// Windows PowerShell, then `%ComSpec%`). `cwd` may start with `~`; without it the shell starts
/// in the home folder. `TERM` comes from the request (`xterm-256color` if empty), plus
/// `COLORTERM=truecolor` and `TERM_PROGRAM=Moorline`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PtyShells;

impl PtyShells {
    /// The spawner; it holds no state, every shell gets its own pty and threads.
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl LocalShellSpawner for PtyShells {
    async fn spawn(
        &self,
        pty: PtyRequest,
        program: Option<String>,
        cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        // Opening a pty and starting a process are blocking system calls.
        tokio::task::spawn_blocking(move || {
            session::start(launch(&pty, program.as_deref(), cwd.as_deref())?)
        })
        .await
        .map_err(|error| KError::Internal(format!("local shell start: {error}")))?
    }
}
