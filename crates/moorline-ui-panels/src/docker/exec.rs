//! Running the panel's docker commands on its host.

use super::view::DockerPanel;
use gpui::Context;
use moorline_api::ids::HostId;
use moorline_api::ssh::{ConnectOptions, ExecOutput, ExecRequest, SessionLease, SessionManager};
use moorline_api::{KError, KResult};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// Captured output per command (logs of chatty containers stay bounded).
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// `sh: docker: not found` and friends.
const NOT_FOUND_EXIT: i32 = 127;

impl DockerPanel {
    /// Runs `command` on the host (connecting first, reconnecting once if the session dropped)
    /// and hands the output to `done`. A command that could not be built goes straight to `done`.
    pub(super) fn exec(
        &mut self,
        command: KResult<String>,
        timeout_secs: u64,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, KResult<ExecOutput>, &mut Context<Self>) + 'static,
    ) {
        let command = match command {
            Ok(command) => command,
            Err(error) => {
                done(self, Err(error), cx);
                cx.notify();
                return;
            }
        };
        let work = on_host(
            self.core.sessions.clone(),
            self.host,
            self.session.clone(),
            request(command, timeout_secs),
        );
        self.runtime.run(cx, work, move |this, result, cx| {
            let output = result.map(|(lease, output)| {
                this.session = Some(lease);
                output
            });
            done(this, output, cx);
            cx.notify();
        });
    }
}

fn request(command: String, timeout_secs: u64) -> ExecRequest {
    ExecRequest {
        command,
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        timeout_secs: Some(timeout_secs),
        pty: false,
        max_output_bytes: Some(MAX_OUTPUT_BYTES),
    }
}

/// Runs `request` on the host's session (`lease`, or a new one), once more on a fresh session
/// if that one is gone; returns the session it ran on, for the next command.
async fn on_host(
    sessions: Arc<dyn SessionManager>,
    host: HostId,
    lease: Option<SessionLease>,
    request: ExecRequest,
) -> KResult<(SessionLease, ExecOutput)> {
    let options = ConnectOptions {
        reuse: true,
        timeout: Some(CONNECT_TIMEOUT),
        initiator: None,
    };
    let lease = match lease {
        Some(lease) => lease,
        None => sessions.connect(host, options.clone()).await?,
    };
    match sessions.exec(lease.id, request.clone()).await {
        Err(KError::Disconnected | KError::NotFound(_)) => {
            let lease = sessions.connect(host, options).await?;
            let output = sessions.exec(lease.id, request).await?;
            Ok((lease, output))
        }
        output => Ok((lease, output?)),
    }
}

/// The stdout of a command that succeeded; a missing `docker` is `NotFound("docker")`, other
/// failures carry docker's own message.
pub(super) fn checked(output: KResult<ExecOutput>) -> KResult<String> {
    let output = output?;
    match output.exit_code {
        Some(0) => Ok(output.stdout),
        Some(NOT_FOUND_EXIT) => Err(KError::NotFound("docker".into())),
        code => {
            let message = output.stderr.trim();
            let message = if message.is_empty() {
                output.stdout.trim()
            } else {
                message
            };
            Err(KError::Remote(match code {
                Some(code) => format!("{message} (exit {code})"),
                None => message.to_owned(),
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(code: i32, stdout: &str, stderr: &str) -> KResult<ExecOutput> {
        Ok(ExecOutput {
            exit_code: Some(code),
            signal: None,
            stdout: stdout.into(),
            stderr: stderr.into(),
            truncated: false,
            duration_ms: 1,
        })
    }

    #[test]
    fn exit_codes_decide_what_the_panel_shows() {
        assert_eq!(checked(output(0, "[]", "")).unwrap(), "[]");
        assert!(matches!(
            checked(output(127, "", "sh: 1: docker: not found")),
            Err(KError::NotFound(what)) if what == "docker"
        ));
        let denied = checked(output(1, "", "permission denied while trying to connect\n"));
        assert!(
            matches!(denied, Err(KError::Remote(message)) if message == "permission denied while trying to connect (exit 1)")
        );
    }
}
