//! [`SftpTransferEngine`]: the `TransferEngine` of moorline.

use super::budget::{MemoryBudget, TRANSFER_MEMORY_BUDGET};
use super::control::{Control, ControlRx};
use super::job::Job;
use super::pool::ConnectionPool;
use super::runner;
use super::side::{RemoteSide, Side};
use super::slots::FileSlots;
use super::validate::validate;
use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::settings::SettingsStore;
use moorline_api::sftp::{Endpoint, TransferEngine, TransferProgress, TransferSpec};
use moorline_api::ssh::SessionManager;
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, watch};

/// Finished transfers kept for `status` and `list`; older ones are forgotten.
const FINISHED_KEPT: usize = 1000;

/// What [`SftpTransferEngine::new`] needs. The engine opens SFTP channels itself on its own
/// connections, so it takes no `RemoteFsFactory`.
pub struct TransferDeps {
    /// Opens the engine's own connections (`reuse: false`) and their SFTP channels.
    pub sessions: Arc<dyn SessionManager>,
    /// Checks that a remote endpoint's host exists before a transfer is queued.
    pub hosts: Arc<dyn HostStore>,
    /// `parallel_files()` and `connections_per_host()`, read as transfers run.
    pub settings: Arc<dyn SettingsStore>,
    /// The core bus: `CoreEvent::Transfer` goes out here.
    pub events: broadcast::Sender<CoreEvent>,
}

struct JobEntry {
    job: Arc<Job>,
    control: watch::Sender<Control>,
}

pub(crate) struct EngineInner {
    hosts: Arc<dyn HostStore>,
    pub(crate) settings: Arc<dyn SettingsStore>,
    events: broadcast::Sender<CoreEvent>,
    pool: ConnectionPool,
    pub(crate) slots: Arc<FileSlots>,
    pub(crate) budget: MemoryBudget,
    jobs: Mutex<Vec<JobEntry>>,
}

impl EngineInner {
    /// One end of a transfer; a server end holds the host's connections while it lives.
    pub(crate) fn side(&self, endpoint: &Endpoint, connections: usize) -> Side {
        match endpoint {
            Endpoint::Local { .. } => Side::Local,
            Endpoint::Remote { host, .. } => Side::Remote(RemoteSide {
                pool: Arc::new(self.pool.host(*host)),
                connections,
            }),
        }
    }
}

/// Transfers between this machine and servers: see the crate documentation.
pub struct SftpTransferEngine {
    inner: Arc<EngineInner>,
}

impl SftpTransferEngine {
    /// Starts with an empty queue; connections open when transfers need them.
    pub fn new(deps: TransferDeps) -> Self {
        Self {
            inner: Arc::new(EngineInner {
                hosts: deps.hosts,
                slots: FileSlots::new(Arc::clone(&deps.settings)),
                settings: deps.settings,
                events: deps.events,
                pool: ConnectionPool::new(deps.sessions),
                budget: MemoryBudget::new(TRANSFER_MEMORY_BUDGET),
                jobs: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Source paths a transfer left out: symlinks with this machine on either end, special
    /// files and names that are not UTF-8. `None` for an unknown id. (`TransferProgress` has no
    /// field for them yet, see docs/interface-requests/P2.md.)
    pub fn skipped(&self, id: TransferId) -> Option<Vec<String>> {
        self.job(id).map(|(job, _)| job.skipped())
    }

    fn job(&self, id: TransferId) -> Option<(Arc<Job>, watch::Sender<Control>)> {
        locked(&self.inner.jobs)
            .iter()
            .find(|entry| entry.job.id() == id)
            .map(|entry| (Arc::clone(&entry.job), entry.control.clone()))
    }

    fn known(&self, id: TransferId) -> KResult<(Arc<Job>, watch::Sender<Control>)> {
        self.job(id)
            .ok_or_else(|| KError::NotFound(format!("transfer {id}")))
    }

    fn register(&self, job: Arc<Job>, control: watch::Sender<Control>) {
        let mut jobs = locked(&self.inner.jobs);
        let finished = jobs.iter().filter(|entry| entry.job.is_finished()).count();
        if finished >= FINISHED_KEPT
            && let Some(oldest) = jobs.iter().position(|entry| entry.job.is_finished())
        {
            jobs.remove(oldest);
        }
        jobs.push(JobEntry { job, control });
    }
}

#[async_trait]
impl TransferEngine for SftpTransferEngine {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId> {
        validate(&spec)?;
        for endpoint in [&spec.source, &spec.destination] {
            if let Endpoint::Remote { host, .. } = endpoint {
                self.inner.hosts.host(*host).await?;
            }
        }
        let id = TransferId::new();
        let job = Job::new(id, self.inner.events.clone());
        let (control, watched) = watch::channel(Control::Run);
        self.register(Arc::clone(&job), control);
        job.publish(true);
        let inner = Arc::clone(&self.inner);
        tokio::spawn(runner::run(inner, job, spec, ControlRx::new(watched)));
        Ok(id)
    }

    async fn pause(&self, id: TransferId) -> KResult<()> {
        let (job, control) = self.known(id)?;
        if job.pause() {
            control.send_replace(Control::Pause);
        }
        Ok(())
    }

    async fn resume(&self, id: TransferId) -> KResult<()> {
        let (job, control) = self.known(id)?;
        if job.resume() {
            control.send_replace(Control::Run);
        }
        Ok(())
    }

    async fn cancel(&self, id: TransferId) -> KResult<()> {
        let (job, control) = self.known(id)?;
        if !job.is_finished() {
            control.send_replace(Control::Cancel);
        }
        Ok(())
    }

    fn status(&self, id: TransferId) -> Option<TransferProgress> {
        self.job(id).map(|(job, _)| job.snapshot())
    }

    fn list(&self) -> Vec<TransferProgress> {
        locked(&self.inner.jobs)
            .iter()
            .map(|entry| entry.job.snapshot())
            .collect()
    }
}
