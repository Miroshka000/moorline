//! One file of a transfer: the conflict policy, `<name>.moorline-part`, resume, the copy with
//! retries over fresh connections, then preserve, verify and the rename into place.

use super::conflict::{Placement, is_newer, place_file};
use super::control::ControlRx;
use super::copy::{CopyEnv, Frontier, Sink, Source, copy_range};
use super::plan::FileItem;
use super::runner::RunCtx;
use super::side::{Kind, Side};
use crate::path::PART_SUFFIX;
use moorline_api::sftp::{ConflictPolicy, TRANSFER_CHUNK_BYTES, TRANSFER_REQUESTS_IN_FLIGHT};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::Duration;

/// Connection errors retried over fresh connections before the file fails.
const MAX_RETRIES: u32 = 3;
/// Wait before the first retry; doubled each time, with ±25 % jitter.
const RETRY_BASE: Duration = Duration::from_secs(1);
/// Chunks written to a server can land out of order, but only within one window; after a crash
/// a part may have holes there, so `Resume` starts that far before its end.
const RESUME_BACKOFF: u64 = (TRANSFER_REQUESTS_IN_FLIGHT * TRANSFER_CHUNK_BYTES) as u64;
/// How long cutting a failed part back to its written prefix may take.
const TRUNCATE_TIMEOUT: Duration = Duration::from_secs(10);
/// setuid and setgid never survive `preserve`.
const SET_ID_BITS: u32 = 0o6000;

/// Copies one planned file; returns once it is in place (or not needed). `control` holds the
/// file's slot.
pub(crate) async fn copy_file(ctx: Arc<RunCtx>, item: FileItem, control: ControlRx) -> KResult<()> {
    let file = FileRun { ctx: &ctx, control };
    file.control.clone().proceed().await?;
    let target = match place_file(&ctx.dest, &item.dst, ctx.policy, &item.meta).await? {
        Placement::NotNeeded => {
            ctx.job.file_not_copied(item.meta.size);
            return Ok(());
        }
        Placement::CopyTo(target) => target,
    };
    ctx.job.file_started(&item.src);
    let copied = copy_to(&file, &item, &target).await;
    ctx.job.file_finished(&item.src, copied.is_ok());
    copied
}

/// A file being copied: the transfer's context and the file's own view of the controls.
struct FileRun<'a> {
    ctx: &'a RunCtx,
    control: ControlRx,
}

async fn copy_to(file: &FileRun<'_>, item: &FileItem, target: &str) -> KResult<()> {
    let ctx = file.ctx;
    let part = format!("{target}{PART_SUFFIX}");
    let start = if ctx.policy == ConflictPolicy::Resume {
        resume_offset(ctx, item, &part).await?
    } else {
        0
    };
    ctx.job.add_bytes(start);
    let frontier = Frontier::new(start);
    if let Err(error) = copy_with_retries(file, item, &part, &frontier, start == 0).await {
        keep_written_prefix(&ctx.dest, &part, &frontier).await;
        return Err(error);
    }
    finish(ctx, item, &part, target).await
}

/// Where a `Resume` continues: the part must not be longer than the source nor older than the
/// source's last change.
async fn resume_offset(ctx: &RunCtx, item: &FileItem, part: &str) -> KResult<u64> {
    let Some(have) = ctx.dest.meta(part, false).await? else {
        return Ok(0);
    };
    let stale = is_newer(item.meta.mtime, have.mtime);
    if have.kind != Kind::File || have.size > item.meta.size || stale {
        return Ok(0);
    }
    let backoff = if ctx.dest.is_local() {
        0
    } else {
        RESUME_BACKOFF
    };
    Ok(have.size.saturating_sub(backoff))
}

fn is_retryable(error: &KError) -> bool {
    matches!(
        error,
        KError::Disconnected | KError::Timeout { .. } | KError::Connection(_)
    )
}

async fn copy_with_retries(
    file: &FileRun<'_>,
    item: &FileItem,
    part: &str,
    frontier: &Frontier,
    fresh: bool,
) -> KResult<()> {
    let ctx = file.ctx;
    let mut control = file.control.clone();
    let mut attempt = 0;
    loop {
        match attempt_copy(file, item, part, frontier, fresh && attempt == 0).await {
            Err(error) if is_retryable(&error) && attempt < MAX_RETRIES => {
                attempt += 1;
                ctx.job.sub_bytes(frontier.forget_ahead());
                tracing::info!(%error, attempt, "retrying a file over a fresh connection");
                wait_before_retry(attempt, &mut control).await?;
            }
            result => return result,
        }
    }
}

async fn wait_before_retry(attempt: u32, control: &mut ControlRx) -> KResult<()> {
    let wait = RETRY_BASE
        .saturating_mul(1 << (attempt - 1).min(8))
        .mul_f64(rand::random_range(0.75..1.25));
    tokio::select! {
        () = tokio::time::sleep(wait) => {}
        () = control.cancelled() => return Err(KError::Cancelled),
    }
    control.proceed().await
}

/// One try: open both ends, copy from the frontier to the end, close.
async fn attempt_copy(
    file: &FileRun<'_>,
    item: &FileItem,
    part: &str,
    frontier: &Frontier,
    fresh: bool,
) -> KResult<()> {
    let ctx = file.ctx;
    let lanes = ctx.lanes_for(item.meta.size);
    let source = Source::open(&ctx.source, &item.src, lanes).await?;
    let sink = match Sink::open(&ctx.dest, part, lanes, fresh).await {
        Ok(sink) => sink,
        Err(error) => {
            source.close().await;
            return Err(error);
        }
    };
    let chunk = source.chunk_len().min(sink.chunk_len());
    let env = CopyEnv {
        budget: &ctx.budget,
        control: &file.control,
        frontier,
        job: &ctx.job,
    };
    let from = frontier.contiguous();
    let copied = copy_range(&source, &sink, from..item.meta.size, chunk, &env).await;
    let closed = sink.close().await;
    source.close().await;
    copied?;
    closed
}

/// After a failure, cuts a server-side part back to what is written without gaps, so a later
/// `Resume` can trust its size. A local part is written in order and needs nothing.
async fn keep_written_prefix(dest: &Side, part: &str, frontier: &Frontier) {
    if dest.is_local() {
        return;
    }
    let cut = tokio::time::timeout(TRUNCATE_TIMEOUT, dest.truncate(part, frontier.contiguous()));
    match cut.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => tracing::debug!(%error, "could not cut a part file back"),
        Err(_) => tracing::debug!("cutting a part file back timed out"),
    }
}

/// Mode and times, the checksum, then the rename that makes the copy visible.
async fn finish(ctx: &RunCtx, item: &FileItem, part: &str, target: &str) -> KResult<()> {
    if ctx.preserve {
        let mode = item.meta.mode.map(|mode| mode & !SET_ID_BITS);
        let times = item
            .meta
            .mtime
            .map(|mtime| (item.meta.atime.unwrap_or(mtime), mtime));
        ctx.dest.set_meta(part, mode, times).await?;
    }
    if ctx.verify {
        let (source, copy) = tokio::try_join!(ctx.source.sha256(&item.src), ctx.dest.sha256(part))?;
        if source != copy {
            if let Err(error) = ctx.dest.remove_file(part).await {
                tracing::debug!(%error, "could not remove a part that failed verification");
            }
            return Err(KError::Io(format!(
                "{target}: the SHA-256 of the copy differs from the source"
            )));
        }
    }
    ctx.dest.rename_over(part, target).await
}
