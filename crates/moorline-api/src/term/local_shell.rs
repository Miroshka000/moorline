use crate::KResult;
use crate::ssh::{PtyRequest, ShellHandle};
use async_trait::async_trait;

/// Local terminals on this machine (portable-pty). Implemented by `moorline-term`.
#[async_trait]
pub trait LocalShellSpawner: Send + Sync + 'static {
    /// Start `program` (default: the user's login shell) in `cwd` (default: home) inside a pty.
    /// The handle is the same as for an SSH shell, with `session = None`.
    async fn spawn(
        &self,
        pty: PtyRequest,
        program: Option<String>,
        cwd: Option<String>,
    ) -> KResult<ShellHandle>;
}
