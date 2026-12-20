use super::{JobEnd, StreamBuffer};
use crate::output::redacted;
use crate::sync::{lock, publish};
use moorline_api::agent::{DEFAULT_RESULT_BYTES, JobStatus, JobStatusReq};
use moorline_api::event::CoreEvent;
use moorline_api::ids::{HostId, JobId};
use moorline_api::ssh::ExecOutput;
use moorline_api::{KError, KResult};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, watch};

/// Jobs running at once; one more is refused until one ends.
const MAX_RUNNING_JOBS: usize = 32;
/// Finished jobs kept for `job_status`; the oldest go first.
const MAX_FINISHED_JOBS: usize = 32;

/// What a job has produced so far.
#[derive(Debug, Default)]
pub struct JobState {
    pub stdout: StreamBuffer,
    pub stderr: StreamBuffer,
    /// How and after how long it ended; `None` while it runs.
    pub end: Option<(JobEnd, Duration)>,
}

struct Job {
    client: String,
    hosts: Vec<HostId>,
    state: Arc<Mutex<JobState>>,
    cancel: watch::Sender<bool>,
    /// Start order, for dropping the oldest finished jobs.
    order: u64,
}

impl Job {
    fn finished(&self) -> bool {
        lock(&self.state).end.is_some()
    }
}

#[derive(Default)]
struct Table {
    jobs: HashMap<JobId, Job>,
    started: u64,
}

/// Background work of agents: an `exec` that outlives `background_after_secs`, image actions,
/// image transfers. A job belongs to the client that started it and to its hosts: another client,
/// or anyone once a host is hidden, gets `NotFound`.
#[derive(Clone)]
pub struct Jobs {
    table: Arc<Mutex<Table>>,
    events: broadcast::Sender<CoreEvent>,
}

/// The work of one job: it fills the state and ends when its command does or `cancel` turns true.
pub trait JobWork: Future<Output = (JobEnd, Duration)> + Send + 'static {}
impl<F: Future<Output = (JobEnd, Duration)> + Send + 'static> JobWork for F {}

impl Jobs {
    pub fn new(events: broadcast::Sender<CoreEvent>) -> Self {
        Self {
            table: Arc::default(),
            events,
        }
    }

    /// Registers a job of `client` on `hosts` and runs `work` for it. The receiver turns true
    /// when the job has ended.
    pub fn spawn<W: JobWork>(
        &self,
        client: &str,
        hosts: Vec<HostId>,
        work: impl FnOnce(Arc<Mutex<JobState>>, watch::Receiver<bool>) -> W,
    ) -> KResult<(JobId, watch::Receiver<bool>)> {
        let id = JobId::new();
        let state = Arc::new(Mutex::new(JobState::default()));
        let (cancel, cancelled) = watch::channel(false);
        let (done_tx, done) = watch::channel(false);
        {
            let mut table = lock(&self.table);
            let running = table.jobs.values().filter(|job| !job.finished()).count();
            if running >= MAX_RUNNING_JOBS {
                return Err(KError::Invalid(format!(
                    "{running} jobs are running: wait for them or cancel some"
                )));
            }
            evict_finished(&mut table);
            table.started += 1;
            let order = table.started;
            table.jobs.insert(
                id,
                Job {
                    client: client.to_owned(),
                    hosts,
                    state: Arc::clone(&state),
                    cancel,
                    order,
                },
            );
        }
        let run = work(Arc::clone(&state), cancelled);
        let events = self.events.clone();
        tokio::spawn(async move {
            let end = run.await;
            lock(&state).end = Some(end);
            let _nobody_waits = done_tx.send(true);
            publish(&events, CoreEvent::JobFinished { job: id });
        });
        Ok((id, done))
    }

    pub fn status(
        &self,
        client: &str,
        req: &JobStatusReq,
        hidden: &[HostId],
    ) -> KResult<JobStatus> {
        let table = lock(&self.table);
        let job = visible(&table, req.job, client, hidden)?;
        let state = lock(&job.state);
        let stdout = state.stdout.read(req.stdout_from, DEFAULT_RESULT_BYTES);
        let stderr = state.stderr.read(req.stderr_from, DEFAULT_RESULT_BYTES);
        Ok(JobStatus {
            job: req.job,
            running: state.end.is_none(),
            stdout: redacted(&stdout.text),
            stdout_next: stdout.next,
            stderr: redacted(&stderr.text),
            stderr_next: stderr.next,
            missed: stdout.missed || stderr.missed,
            // The output itself comes through the cursors above.
            result: state
                .end
                .as_ref()
                .map(|(end, took)| output(&state, end, *took, false)),
        })
    }

    /// Stops a job of `client`; one that has ended already stays as it is.
    pub fn cancel(&self, client: &str, id: JobId, hidden: &[HostId]) -> KResult<()> {
        let table = lock(&self.table);
        let job = visible(&table, id, client, hidden)?;
        job.cancel.send_replace(true);
        Ok(())
    }

    /// Stops a job whatever its client: its call was cancelled before it handed the id out.
    pub fn abandon(&self, id: JobId) {
        if let Some(job) = lock(&self.table).jobs.get(&id) {
            job.cancel.send_replace(true);
        }
    }

    /// The whole kept output of an ended job, which leaves the table.
    pub fn take_output(&self, id: JobId) -> Option<ExecOutput> {
        let mut table = lock(&self.table);
        let ended = table.jobs.get(&id).is_some_and(Job::finished);
        let job = ended.then(|| table.jobs.remove(&id)).flatten()?;
        let state = lock(&job.state);
        let (end, took) = state.end.as_ref()?;
        Some(output(&state, end, *took, true))
    }
}

/// Stdout and stderr are filled only with `with_text`; `truncated` tells that output was dropped.
fn output(state: &JobState, end: &JobEnd, took: Duration, with_text: bool) -> ExecOutput {
    let text = |buffer: &StreamBuffer| {
        if with_text {
            buffer.kept_text()
        } else {
            String::new()
        }
    };
    ExecOutput {
        exit_code: end.exit_code(),
        signal: end.signal(),
        stdout: text(&state.stdout),
        stderr: text(&state.stderr),
        truncated: state.stdout.dropped() || state.stderr.dropped(),
        duration_ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
    }
}

fn visible<'a>(table: &'a Table, id: JobId, client: &str, hidden: &[HostId]) -> KResult<&'a Job> {
    table
        .jobs
        .get(&id)
        .filter(|job| job.client == client && !job.hosts.iter().any(|h| hidden.contains(h)))
        .ok_or_else(|| KError::NotFound(format!("job {id}")))
}

/// Drops the oldest finished jobs beyond [`MAX_FINISHED_JOBS`].
fn evict_finished(table: &mut Table) {
    let mut finished: Vec<(u64, JobId)> = table
        .jobs
        .iter()
        .filter(|(_, job)| job.finished())
        .map(|(id, job)| (job.order, *id))
        .collect();
    if finished.len() < MAX_FINISHED_JOBS {
        return;
    }
    finished.sort_unstable();
    let excess = finished.len() + 1 - MAX_FINISHED_JOBS;
    for (_, id) in finished.into_iter().take(excess) {
        table.jobs.remove(&id);
    }
}
