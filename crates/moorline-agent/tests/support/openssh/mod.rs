//! A test-only `SessionManager` over the system `ssh` client, for e2e tests of the agent before
//! `moorline-ssh` exists. It wraps commands like `moorline-ssh` promises to (cwd and env in a
//! script that `/bin/sh` runs from base64), or, for a "raw" host, hands commands without cwd or
//! env to the login shell as they are, to show they read the same in fish and tcsh.

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::shell::quote_posix;
use moorline_api::ssh::*;
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::oneshot;

mod manager;

pub struct OpenSsh {
    config: PathBuf,
    hosts: Arc<dyn HostStore>,
    /// Hosts whose plain commands go to the login shell unwrapped.
    raw: Vec<HostId>,
    sessions: Mutex<HashMap<SessionId, Target>>,
}

#[derive(Clone)]
struct Target {
    host: HostId,
    address: String,
    port: u16,
    user: String,
    raw: bool,
}

impl OpenSsh {
    pub fn new(config: PathBuf, hosts: Arc<dyn HostStore>, raw: Vec<HostId>) -> Self {
        Self {
            config,
            hosts,
            raw,
            sessions: Mutex::new(HashMap::new()),
        }
    }

    fn target(&self, session: SessionId) -> KResult<Target> {
        self.sessions
            .lock()
            .unwrap()
            .get(&session)
            .cloned()
            .ok_or(KError::Disconnected)
    }

    /// `ssh` to `target` with `extra` options; the remote command follows.
    fn command(&self, target: &Target, extra: &[&str]) -> Command {
        let mut command = Command::new(ssh_program());
        command
            .arg("-F")
            .arg(&self.config)
            .args(["-p", &target.port.to_string()])
            .args(extra)
            .arg(format!("{}@{}", target.user, target.address))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }

    /// What the remote login shell gets for `command` run in `cwd` with `env`.
    fn remote_line(target: &Target, req: &ExecRequest) -> KResult<String> {
        if target.raw && req.cwd.is_none() && req.env.is_empty() {
            return Ok(req.command.clone());
        }
        let mut script = String::new();
        if let Some(cwd) = &req.cwd {
            script.push_str(&format!(
                "cd -- {} || exit 125\n",
                quote_posix(cwd.as_str())?
            ));
        }
        for (name, value) in &req.env {
            script.push_str(&format!(
                "export {}={}\n",
                name.as_str(),
                quote_posix(value)?
            ));
        }
        script.push_str(&req.command);
        let encoded = STANDARD.encode(script);
        Ok(format!(
            "/bin/sh -c 'eval \"$(echo {encoded} | base64 -d)\"'"
        ))
    }

    fn spawn(&self, target: &Target, line: &str, extra: &[&str]) -> KResult<Child> {
        self.command(target, extra)
            .arg(line)
            .spawn()
            .map_err(|e| KError::Connection(format!("ssh: {e}")))
    }
}

/// The `ssh` client: `MOORLINE_TEST_SSH`, else on Windows the system OpenSSH. Git's msys `ssh`
/// reads its Windows command line with Cygwin rules, which drop backslashes from the remote
/// command; the system client reads it as Rust writes it.
fn ssh_program() -> PathBuf {
    if let Some(program) = std::env::var_os("MOORLINE_TEST_SSH") {
        return PathBuf::from(program);
    }
    let system = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join(r"System32\OpenSSH\ssh.exe"))
        .filter(|path| cfg!(windows) && path.exists());
    system.unwrap_or_else(|| PathBuf::from("ssh"))
}

/// Kills the local `ssh` of a streamed command; its channel closes with it.
struct SshProcess(Mutex<Option<oneshot::Sender<()>>>);

#[async_trait]
impl RemoteProcess for SshProcess {
    async fn kill(&self) -> KResult<()> {
        if let Some(kill) = self.0.lock().unwrap().take() {
            let _gone = kill.send(());
        }
        Ok(())
    }
}
