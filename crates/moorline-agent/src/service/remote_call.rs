//! The steps most tools share: one remote part per host in the plan, and short commands whose
//! whole output comes back at once.

use super::AgentServiceImpl;
use crate::call::CallPlan;
use crate::error::AgentError;
use moorline_api::KResult;
use moorline_api::agent::{CallContext, RemoteSubject, ToolClass};
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use moorline_api::shell::{RemotePath, command_line};
use moorline_api::ssh::{ExecOutput, ExecRequest};
use std::collections::BTreeMap;

/// Output kept from a short command.
pub const SHORT_OUTPUT_BYTES: usize = 1024 * 1024;
/// How long a short command may run.
pub const SHORT_TIMEOUT_SECS: u64 = 60;

impl AgentServiceImpl {
    /// `plan` with one part on `host`; a failure to learn the host's facts is audited.
    pub(crate) async fn on_host(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        class: ToolClass,
        subject: RemoteSubject,
        entries: Vec<String>,
    ) -> KResult<CallPlan> {
        match self.facts(host).await {
            Ok(facts) => Ok(plan.remote(host, facts, class, subject, entries)),
            Err(error) => self.gate.fail(cx, &plan, error).await,
        }
    }

    /// Runs `words` (each quoted) on `host` and waits for the whole output (at most
    /// `max_output` bytes per stream).
    pub(crate) async fn run_words<S: AsRef<str>>(
        &self,
        cx: &CallContext,
        host: HostId,
        words: &[S],
        cwd: Option<RemotePath>,
        max_output: usize,
    ) -> KResult<ExecOutput> {
        let lease = self.session(cx, host).await?;
        let request = ExecRequest {
            command: command_line(words)?,
            cwd,
            env: BTreeMap::new(),
            stdin: None,
            timeout_secs: Some(SHORT_TIMEOUT_SECS),
            pty: false,
            max_output_bytes: Some(max_output),
        };
        self.sessions.exec(lease.id, request).await
    }
}

/// `words` run with stderr merged into stdout, in order: `/bin/sh -c 'exec "$@" 2>&1'`. Every
/// word stays quoted, so any login shell passes them on unchanged.
pub fn merged<S: AsRef<str>>(words: &[S]) -> Vec<String> {
    ["/bin/sh", "-c", "exec \"$@\" 2>&1", "sh"]
        .into_iter()
        .map(str::to_owned)
        .chain(words.iter().map(|w| w.as_ref().to_owned()))
        .collect()
}

/// The output of a command that must succeed: a non-zero exit is `KError::Remote` with its
/// message (exit 127, the program is missing, is `KError::Unsupported`).
pub fn succeeded(output: ExecOutput, what: &str) -> KResult<ExecOutput> {
    match output.exit_code {
        Some(0) => Ok(output),
        Some(127) => Err(AgentError::NotInstalled(what.to_owned()).into()),
        code => {
            let message = if output.stderr.trim().is_empty() {
                output.stdout.trim()
            } else {
                output.stderr.trim()
            };
            let failed = AgentError::CommandFailed {
                what: what.to_owned(),
                code: code.map_or_else(|| "a signal".to_owned(), |c| format!("exit {c}")),
                message: crate::output::redacted(last_line(message)),
            };
            Err(failed.into())
        }
    }
}

/// The last line of a message: what a failing CLI usually says about why.
fn last_line(text: &str) -> &str {
    text.lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or(text)
}
