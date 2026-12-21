//! Runs one transfer: plan, folders, links, then the files through the engine's file slots.

use super::budget::MemoryBudget;
use super::conflict::place_link;
use super::control::ControlRx;
use super::engine::EngineInner;
use super::file_task::copy_file;
use super::job::Job;
use super::plan::{FileItem, plan};
use super::side::Side;
use futures::{StreamExt, TryStreamExt};
use moorline_api::sftp::{ConflictPolicy, Endpoint, SEGMENTED_FILE_BYTES, TransferSpec};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use tokio::task::{JoinError, JoinSet};

/// Folders created at once (parents may race their children: creation is `mkdir -p`).
const DIRS_IN_FLIGHT: usize = 8;

/// What every file task of a transfer shares.
pub(crate) struct RunCtx {
    pub(crate) job: Arc<Job>,
    pub(crate) control: ControlRx,
    pub(crate) source: Side,
    pub(crate) dest: Side,
    pub(crate) policy: ConflictPolicy,
    pub(crate) preserve: bool,
    pub(crate) verify: bool,
    pub(crate) budget: MemoryBudget,
    /// Connections per host a big file is split across.
    pub(crate) connections: usize,
}

impl RunCtx {
    /// Connections a file of `size` bytes is copied over.
    pub(crate) fn lanes_for(&self, size: u64) -> usize {
        if size > SEGMENTED_FILE_BYTES {
            self.connections
        } else {
            1
        }
    }
}

pub(crate) fn path_of(endpoint: &Endpoint) -> &str {
    match endpoint {
        Endpoint::Local { path } | Endpoint::Remote { path, .. } => path,
    }
}

/// Runs the transfer to its end and records the final state.
pub(crate) async fn run(
    engine: Arc<EngineInner>,
    job: Arc<Job>,
    spec: TransferSpec,
    control: ControlRx,
) {
    let mut cancel = control.clone();
    let result = tokio::select! {
        // A transfer that already finished keeps its result: its files may be in place.
        biased;
        result = transfer(&engine, &job, &spec, control) => result,
        () = cancel.cancelled() => Err(KError::Cancelled),
    };
    if let Err(error) = &result {
        tracing::info!(transfer = %job.id(), %error, "transfer ended early");
    }
    job.finish(result);
}

async fn transfer(
    engine: &Arc<EngineInner>,
    job: &Arc<Job>,
    spec: &TransferSpec,
    mut control: ControlRx,
) -> KResult<()> {
    let connections = engine.settings.get().connections_per_host() as usize;
    let source = engine.side(&spec.source, connections);
    let dest = engine.side(&spec.destination, connections);
    let (src, dst) = (path_of(&spec.source), path_of(&spec.destination));
    let plan = plan(&source, src, &dest, dst, spec.recursive, &mut control).await?;
    if !plan.skipped.is_empty() {
        tracing::info!(transfer = %job.id(), count = plan.skipped.len(), "links and special files left out");
    }
    job.set_totals(plan.files.len() as u64, plan.bytes_total, plan.skipped);
    control.proceed().await?;
    make_folders(&dest, plan.parent.as_deref(), plan.dirs).await?;
    for link in &plan.links {
        control.proceed().await?;
        place_link(&dest, link, spec.on_conflict).await?;
    }
    let ctx = Arc::new(RunCtx {
        job: Arc::clone(job),
        control,
        source,
        dest,
        policy: spec.on_conflict,
        preserve: spec.preserve,
        verify: spec.verify,
        budget: engine.budget.clone(),
        connections,
    });
    copy_files(engine, ctx, plan.files).await
}

/// Makes the folder a single file lands in (`parent`) or the folders of a tree (`dirs`).
async fn make_folders(dest: &Side, parent: Option<&str>, dirs: Vec<String>) -> KResult<()> {
    if let Some(parent) = parent {
        dest.ensure_dir(parent).await?;
    }
    futures::stream::iter(dirs)
        .map(|dir| async move { dest.make_dirs(&dir).await })
        .buffer_unordered(DIRS_IN_FLIGHT)
        .try_collect::<()>()
        .await
}

/// Starts each file when a slot is free; the first failure stops the rest.
async fn copy_files(
    engine: &Arc<EngineInner>,
    ctx: Arc<RunCtx>,
    files: Vec<FileItem>,
) -> KResult<()> {
    if files.is_empty() {
        ctx.job.start_running();
        return Ok(());
    }
    let mut control = ctx.control.clone();
    let mut tasks = JoinSet::new();
    for item in files {
        let slot = loop {
            tokio::select! {
                slot = control.acquire(&engine.slots) => break slot?,
                Some(finished) = tasks.join_next(), if !tasks.is_empty() => joined(finished)?,
            }
        };
        let file_control = ctx.control.with_slot(&engine.slots, slot);
        tasks.spawn(copy_file(Arc::clone(&ctx), item, file_control));
    }
    while let Some(finished) = tasks.join_next().await {
        joined(finished)?;
    }
    Ok(())
}

fn joined(finished: Result<KResult<()>, JoinError>) -> KResult<()> {
    finished.map_err(|error| KError::Internal(format!("a file task stopped: {error}")))?
}
