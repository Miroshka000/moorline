//! A streamed command run as a job: its output comes back when it ends within
//! `background_after`, its job id otherwise.

use crate::jobs::{Jobs, drive};
use crate::output::{fit_output, redacted};
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{CallContext, DEFAULT_RESULT_BYTES, ExecResult};
use moorline_api::ids::{HostId, JobId};
use moorline_api::ssh::{ExecOutput, ExecStream, SessionLease};
use std::time::Duration;

/// Longest `timeout_secs` and `background_after_secs` honoured: a week.
const MAX_WAIT_SECS: u64 = 7 * 24 * 3600;

/// A command started for a job.
pub struct Started {
    pub host: HostId,
    /// Keeps the session up while the job runs.
    pub lease: SessionLease,
    pub stream: ExecStream,
    pub stdin: Option<String>,
    pub timeout_secs: u64,
}

/// Stops the job when its call is dropped before the job id was handed out (IPC `Cancel`).
struct AbandonOnDrop {
    jobs: Jobs,
    job: Option<JobId>,
}

impl Drop for AbandonOnDrop {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            self.jobs.abandon(job);
        }
    }
}

/// A command to run as a job.
pub struct JobCommand {
    pub host: HostId,
    pub command: String,
    pub stdin: Option<String>,
    pub timeout_secs: u64,
    pub background_after_secs: u64,
}

impl AgentServiceImpl {
    /// Starts `job` over a streamed exec and runs it as a job of the calling client.
    pub(crate) async fn start_job(&self, cx: &CallContext, job: JobCommand) -> KResult<ExecResult> {
        let lease = self.session(cx, job.host).await?;
        let stream = self
            .sessions
            .exec_stream(lease.id, job.command, false)
            .await?;
        let started = Started {
            host: job.host,
            lease,
            stream,
            stdin: job.stdin,
            timeout_secs: job.timeout_secs,
        };
        self.run_job(cx, started, job.background_after_secs).await
    }

    /// Runs `started` as a job of the calling client and waits up to `background_after_secs`
    /// (0: never) for it to end.
    pub(crate) async fn run_job(
        &self,
        cx: &CallContext,
        started: Started,
        background_after_secs: u64,
    ) -> KResult<ExecResult> {
        let Started {
            host,
            lease,
            stream,
            stdin,
            timeout_secs,
        } = started;
        let timeout = Duration::from_secs(timeout_secs.clamp(1, MAX_WAIT_SECS));
        let (job, mut done) =
            self.jobs
                .spawn(&cx.client, vec![host], move |state, cancel| async move {
                    let _session = lease;
                    drive(stream, stdin, timeout, cancel, state).await
                })?;
        let mut guard = AbandonOnDrop {
            jobs: self.jobs.clone(),
            job: Some(job),
        };
        let wait = Duration::from_secs(background_after_secs.min(MAX_WAIT_SECS));
        if background_after_secs > 0
            && tokio::time::timeout(wait, done.wait_for(|ended| *ended))
                .await
                .is_ok()
            && let Some(output) = self.jobs.take_output(job)
        {
            guard.job = None;
            return Ok(ExecResult::Done(answer(output)));
        }
        guard.job = None;
        Ok(ExecResult::Background { job })
    }
}

/// An output as the model gets it: secrets redacted, head and tail within the budget.
pub fn answer(mut output: ExecOutput) -> ExecOutput {
    output.stdout = redacted(&output.stdout);
    output.stderr = redacted(&output.stderr);
    fit_output(output, DEFAULT_RESULT_BYTES)
}
