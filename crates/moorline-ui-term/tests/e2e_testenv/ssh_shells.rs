//! A test-only `LocalShellSpawner` that runs the system `ssh -tt` to a testenv server over
//! pipes: the remote side gets a real pty and bash, its raw output reaches the view untouched.
//! It stands in for `moorline-ssh` (P1) until the packages are merged. Resizes cannot reach the
//! remote through pipes; the tests size the pty with `stty`.

use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::LocalShellSpawner;
use moorline_api::{KError, KResult};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{mpsc, oneshot};

/// Output read at once from ssh.
const READ_CHUNK: usize = 16 * 1024;

pub struct SshShells {
    _dir: tempfile::TempDir,
    key: PathBuf,
    known_hosts: PathBuf,
    host: String,
    port: u16,
}

impl SshShells {
    /// Shells of the test user on `server`, logging in with the test key and checking the
    /// server's fixed host key.
    pub fn new(env: &TestEnv, server: Server) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("p8-key");
        std::fs::write(&key, env.private_key(TestKey::Ed25519).unwrap()).unwrap();
        owner_only(&key);
        let host_key = env.host_key(server).unwrap();
        let key_part: Vec<&str> = host_key.split_whitespace().take(2).collect();
        let known_hosts = dir.path().join("known_hosts");
        std::fs::write(
            &known_hosts,
            format!(
                "[{}]:{} {}\n",
                env.host,
                env.port(server),
                key_part.join(" ")
            ),
        )
        .unwrap();
        Self {
            _dir: dir,
            key,
            known_hosts,
            host: env.host.clone(),
            port: env.port(server),
        }
    }
}

fn owner_only(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap();
        let status = std::process::Command::new("icacls")
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("{user}:F")])
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "icacls");
    }
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

impl SshShells {
    fn command(&self, term: &str) -> Command {
        let mut command = Command::new("ssh");
        command
            .args(["-tt", "-q", "-e", "none"])
            .args(["-o", "BatchMode=yes", "-o", "IdentitiesOnly=yes"])
            .args(["-o", "StrictHostKeyChecking=yes"])
            .args([
                "-o",
                &format!("UserKnownHostsFile={}", slashes(&self.known_hosts)),
            ])
            .args(["-i", &slashes(&self.key)])
            .args(["-p", &self.port.to_string()])
            .arg(format!("{USER}@{}", self.host))
            .env("TERM", term)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        command
    }
}

/// Shell input to ssh's stdin; resizes cannot go through pipes.
async fn forward_input(mut input: mpsc::Receiver<ShellInput>, mut stdin: ChildStdin) {
    while let Some(item) = input.recv().await {
        match item {
            ShellInput::Data(bytes) => {
                if stdin.write_all(&bytes).await.is_err() || stdin.flush().await.is_err() {
                    break;
                }
            }
            ShellInput::Resize { .. } => {}
            ShellInput::Eof => break,
        }
    }
}

/// ssh's stdout to the shell output, then the exit code.
async fn forward_output(
    mut child: Child,
    mut stdout: ChildStdout,
    output: mpsc::Sender<Bytes>,
    exit: oneshot::Sender<Option<i32>>,
) {
    let mut buffer = vec![0u8; READ_CHUNK];
    loop {
        match stdout.read(&mut buffer).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if output
                    .send(Bytes::copy_from_slice(&buffer[..n]))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        }
    }
    let code = child.wait().await.ok().and_then(|status| status.code());
    // Nobody waiting for the code is fine in a test.
    let _ = exit.send(code);
}

#[async_trait]
impl LocalShellSpawner for SshShells {
    async fn spawn(
        &self,
        pty: PtyRequest,
        _program: Option<String>,
        _cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        let mut child = self
            .command(&pty.term)
            .spawn()
            .map_err(|e| KError::Connection(format!("ssh: {e}")))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| KError::Internal("stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| KError::Internal("stdout".into()))?;
        let (input, input_rx) = mpsc::channel(256);
        let (output_tx, output) = mpsc::channel(256);
        let (exit_tx, exit) = oneshot::channel();
        tokio::spawn(forward_input(input_rx, stdin));
        tokio::spawn(forward_output(child, stdout, output_tx, exit_tx));
        Ok(ShellHandle {
            id: ShellId::new(),
            session: None,
            input,
            output,
            exit,
        })
    }
}
