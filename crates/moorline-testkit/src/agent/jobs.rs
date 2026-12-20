//! Background jobs of the fake agent: an `exec` that outlives `background_after_secs`, and image
//! transfers. A job belongs to the client that started it.

use crate::sync::{locked, publish};
use moorline_api::agent::{DEFAULT_RESULT_BYTES, JobStatus, JobStatusReq};
use moorline_api::event::CoreEvent;
use moorline_api::ids::JobId;
use moorline_api::ssh::ExecOutput;
use moorline_api::{KError, KResult};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, oneshot};
use tokio::task::AbortHandle;

struct Job {
    client: String,
    result: Option<KResult<ExecOutput>>,
    abort: AbortHandle,
}

#[derive(Default, Clone)]
pub(super) struct Jobs(Arc<Mutex<HashMap<JobId, Job>>>);

impl Jobs {
    /// Runs `work` as a job of `client`; the receiver fires when it is done.
    pub(super) fn spawn(
        &self,
        client: &str,
        events: broadcast::Sender<CoreEvent>,
        work: impl Future<Output = KResult<ExecOutput>> + Send + 'static,
    ) -> (JobId, oneshot::Receiver<()>) {
        let id = JobId::new();
        let (done_tx, done) = oneshot::channel();
        let table = self.clone();
        // The table entry exists before the task can finish: it is inserted under the lock below.
        let mut jobs = locked(&self.0);
        let task = tokio::spawn(async move {
            let result = work.await;
            if let Some(job) = locked(&table.0).get_mut(&id) {
                job.result = Some(result);
            }
            publish(&events, CoreEvent::JobFinished { job: id });
            let _nobody_waits = done_tx.send(());
        });
        jobs.insert(
            id,
            Job {
                client: client.to_owned(),
                result: None,
                abort: task.abort_handle(),
            },
        );
        (id, done)
    }

    /// The result of a finished job, which leaves the table.
    pub(super) fn take_finished(&self, id: JobId) -> Option<KResult<ExecOutput>> {
        let mut jobs = locked(&self.0);
        let result = jobs.get_mut(&id)?.result.take()?;
        jobs.remove(&id);
        Some(result)
    }

    pub(super) fn status(&self, client: &str, req: &JobStatusReq) -> KResult<JobStatus> {
        let jobs = locked(&self.0);
        let job = jobs
            .get(&req.job)
            .filter(|job| job.client == client)
            .ok_or_else(|| missing(req.job))?;
        let output = match &job.result {
            Some(Err(error)) => return Err(error.clone()),
            Some(Ok(output)) => Some(output.clone()),
            None => None,
        };
        let (stdout, stdout_next) =
            slice(output.as_ref().map_or("", |o| &o.stdout), req.stdout_from);
        let (stderr, stderr_next) =
            slice(output.as_ref().map_or("", |o| &o.stderr), req.stderr_from);
        Ok(JobStatus {
            job: req.job,
            running: job.result.is_none(),
            stdout,
            stdout_next,
            stderr,
            stderr_next,
            missed: false,
            result: output,
        })
    }

    pub(super) fn cancel(&self, client: &str, id: JobId) -> KResult<()> {
        let mut jobs = locked(&self.0);
        let job = jobs
            .get_mut(&id)
            .filter(|job| job.client == client)
            .ok_or_else(|| missing(id))?;
        job.abort.abort();
        job.result.get_or_insert(Err(KError::Cancelled));
        Ok(())
    }
}

fn missing(id: JobId) -> KError {
    KError::NotFound(format!("job {id}"))
}

/// Output from byte `from` on, at most `DEFAULT_RESULT_BYTES`, and where the next call starts.
fn slice(text: &str, from: u64) -> (String, u64) {
    let mut start = usize::try_from(from).unwrap_or(usize::MAX).min(text.len());
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = (start + DEFAULT_RESULT_BYTES).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[start..end].to_owned(), end as u64)
}
