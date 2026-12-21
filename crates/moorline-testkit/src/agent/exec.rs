//! `exec`, `job_status`, `job_cancel`.

use super::FakeAgentService;
use super::plan::CallPlan;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, DEFAULT_RESULT_BYTES, ExecReq, ExecResult, JOB_OUTPUT_KEPT_BYTES, RemoteSubject,
    ToolClass, ToolName,
};
use moorline_api::model::Host;
use moorline_api::ssh::{ExecOutput, ExecRequest};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// A stand-in for the real classifier (P6): these run as Read, `sudo` is Dangerous, the rest
/// Exec. The decision itself is always `evaluate`'s.
const FAKE_READ_ONLY_COMMANDS: &[&str] = &[
    "uptime", "df -h", "free -m", "whoami", "hostname", "uname -a", "id", "ls", "ls -la", "ps aux",
];

fn exec_class(req: &ExecReq) -> ToolClass {
    if req.sudo {
        ToolClass::Dangerous
    } else if FAKE_READ_ONLY_COMMANDS.contains(&req.command.trim()) {
        ToolClass::Read
    } else {
        ToolClass::Exec
    }
}

impl FakeAgentService {
    pub(super) async fn run_exec(&self, cx: &CallContext, req: ExecReq) -> KResult<ExecResult> {
        let host = self
            .resolve_audited(cx, ToolName::Exec, &req.host, &req.command)
            .await?;
        let subject = RemoteSubject::Command(req.command.clone());
        let plan = CallPlan::new(ToolName::Exec, &req.command);
        let plan = self
            .on_host(cx, plan, &host, exec_class(&req), subject)
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = self.exec_on(cx, &host, req).await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    async fn exec_on(&self, cx: &CallContext, host: &Host, req: ExecReq) -> KResult<ExecResult> {
        let lease = self.session(cx, host.id).await?;
        let request = ExecRequest {
            command: req.command,
            cwd: req.cwd,
            env: BTreeMap::new(),
            stdin: req.stdin,
            timeout_secs: Some(req.timeout_secs),
            pty: false,
            max_output_bytes: Some(JOB_OUTPUT_KEPT_BYTES),
        };
        let sessions = Arc::clone(&self.gate.deps.sessions);
        let work = async move { sessions.exec(lease.id, request).await };
        let (job, done) = self
            .jobs
            .spawn(&cx.client, self.gate.deps.events.clone(), work);
        let wait = Duration::from_secs(req.background_after_secs);
        if req.background_after_secs > 0
            && tokio::time::timeout(wait, done).await.is_ok()
            && let Some(result) = self.jobs.take_finished(job)
        {
            return result.map(|output| ExecResult::Done(head_and_tail(output)));
        }
        Ok(ExecResult::Background { job })
    }
}

/// Keeps the head and the tail of each stream within `DEFAULT_RESULT_BYTES`.
fn head_and_tail(mut output: ExecOutput) -> ExecOutput {
    let (stdout, cut_out) = cut(&output.stdout, DEFAULT_RESULT_BYTES);
    let (stderr, cut_err) = cut(&output.stderr, DEFAULT_RESULT_BYTES);
    output.stdout = stdout;
    output.stderr = stderr;
    output.truncated |= cut_out || cut_err;
    output
}

fn cut(text: &str, budget: usize) -> (String, bool) {
    if text.len() <= budget {
        return (text.to_owned(), false);
    }
    let mut head = budget / 2;
    while !text.is_char_boundary(head) {
        head -= 1;
    }
    let mut tail = text.len() - budget / 2;
    while !text.is_char_boundary(tail) {
        tail += 1;
    }
    (format!("{}\n…\n{}", &text[..head], &text[tail..]), true)
}
