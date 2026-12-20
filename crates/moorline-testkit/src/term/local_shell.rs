use crate::ssh::ExecContext;
use crate::ssh::ExecTable;
use crate::ssh::shell::{LineRunner, ShellSpec, spawn_shell};
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ssh::{PtyRequest, ShellHandle};
use moorline_api::term::LocalShellSpawner;
use std::sync::Arc;

/// [`LocalShellSpawner`] that starts an echo shell (`session = None`): typing is echoed, lines
/// run through the [`ExecTable`] as on a host, `exit` ends it. Nothing runs on this machine.
pub struct FakeLocalShells {
    exec: ExecTable,
}

impl FakeLocalShells {
    pub fn new(exec: ExecTable) -> Self {
        Self { exec }
    }
}

#[async_trait]
impl LocalShellSpawner for FakeLocalShells {
    async fn spawn(
        &self,
        _pty: PtyRequest,
        program: Option<String>,
        cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        let exec = self.exec.clone();
        let cx = ExecContext {
            hostname: "localhost".to_owned(),
            user: "me".to_owned(),
            home: "/home/me".to_owned(),
            cwd: cwd.clone(),
            ..ExecContext::default()
        };
        let run: LineRunner = Arc::new(move |line| exec.run(None, line, &cx));
        let program = program.unwrap_or_else(|| "sh".to_owned());
        let banner = format!("local {program} in {}\r\n", cwd.as_deref().unwrap_or("~"));
        Ok(spawn_shell(ShellSpec {
            session: None,
            banner,
            prompt: "me@localhost$ ".to_owned(),
            run,
            epoch: None,
        }))
    }
}
