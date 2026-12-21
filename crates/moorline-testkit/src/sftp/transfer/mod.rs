//! [`FakeTransferEngine`]: copies between fake servers and this machine's disk at a simulated
//! pace, with the queue states, conflict policies, `.moorline-part` resume, verify and progress
//! events of the real engine. One file at a time: parallelism is the real engine's business.

mod plan;
mod run;
mod side;

use super::FakeFsWorld;
use crate::sync::{locked, publish};
use async_trait::async_trait;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferEngine, TransferProgress, TransferSpec, TransferState};
use moorline_api::{KError, KResult};
use run::Runner;
use side::side_of;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, watch};

/// Simulated speed: `chunk_bytes` every `tick` (default 256 KiB per 10 ms ≈ 25 MiB/s).
#[derive(Debug, Clone, Copy)]
pub struct TransferPace {
    pub chunk_bytes: usize,
    pub tick: Duration,
}

impl Default for TransferPace {
    fn default() -> Self {
        Self {
            chunk_bytes: 256 * 1024,
            tick: Duration::from_millis(10),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Control {
    Run,
    Pause,
    Cancel,
}

struct Job {
    progress: TransferProgress,
    control: watch::Sender<Control>,
}

/// Transfers in start order.
type Jobs = Arc<Mutex<Vec<(TransferId, Job)>>>;

pub struct FakeTransferEngine {
    world: FakeFsWorld,
    events: broadcast::Sender<CoreEvent>,
    pace: TransferPace,
    jobs: Jobs,
}

impl FakeTransferEngine {
    pub fn new(world: FakeFsWorld, events: broadcast::Sender<CoreEvent>) -> Self {
        Self::with_pace(world, events, TransferPace::default())
    }

    pub fn with_pace(
        world: FakeFsWorld,
        events: broadcast::Sender<CoreEvent>,
        pace: TransferPace,
    ) -> Self {
        Self {
            world,
            events,
            pace,
            jobs: Jobs::default(),
        }
    }

    /// Sends `control` to an unfinished transfer; finished ones ignore it.
    fn control(&self, id: TransferId, control: Control) -> KResult<()> {
        let jobs = locked(&self.jobs);
        let (_, job) = jobs
            .iter()
            .find(|(job_id, _)| *job_id == id)
            .ok_or_else(|| KError::NotFound(format!("transfer {id}")))?;
        let finished = matches!(
            job.progress.state,
            TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled
        );
        if !finished {
            job.control.send_replace(control);
        }
        Ok(())
    }
}

#[async_trait]
impl TransferEngine for FakeTransferEngine {
    async fn start(&self, spec: TransferSpec) -> KResult<TransferId> {
        let (source, src) = side_of(&spec.source, &self.world);
        let (dest, dst) = side_of(&spec.destination, &self.world);
        let recursive = spec.recursive;
        let planning = (source.clone(), dest.clone());
        let plan = tokio::task::spawn_blocking(move || {
            plan::plan(&planning.0, &src, &planning.1, &dst, recursive)
        })
        .await
        .map_err(|e| KError::Internal(format!("planning a transfer: {e}")))??;
        let id = TransferId::new();
        let progress = TransferProgress {
            id,
            state: TransferState::Queued,
            files_total: plan.files_total,
            files_done: 0,
            bytes_total: plan.bytes_total,
            bytes_done: 0,
            bytes_per_sec: 0,
            active_files: Vec::new(),
            skipped: Vec::new(),
            skipped_total: 0,
        };
        let (control_tx, control) = watch::channel(Control::Run);
        locked(&self.jobs).push((
            id,
            Job {
                progress: progress.clone(),
                control: control_tx,
            },
        ));
        publish(&self.events, CoreEvent::Transfer(progress.clone()));
        let runner = Runner {
            id,
            spec,
            source,
            dest,
            plan,
            jobs: Arc::clone(&self.jobs),
            events: self.events.clone(),
            pace: self.pace,
            control,
            progress,
        };
        tokio::task::spawn_blocking(move || runner.run());
        Ok(id)
    }

    async fn pause(&self, id: TransferId) -> KResult<()> {
        self.control(id, Control::Pause)
    }

    async fn resume(&self, id: TransferId) -> KResult<()> {
        self.control(id, Control::Run)
    }

    async fn cancel(&self, id: TransferId) -> KResult<()> {
        self.control(id, Control::Cancel)
    }

    fn status(&self, id: TransferId) -> Option<TransferProgress> {
        locked(&self.jobs)
            .iter()
            .find(|(job_id, _)| *job_id == id)
            .map(|(_, job)| job.progress.clone())
    }

    fn list(&self) -> Vec<TransferProgress> {
        locked(&self.jobs)
            .iter()
            .map(|(_, job)| job.progress.clone())
            .collect()
    }
}
