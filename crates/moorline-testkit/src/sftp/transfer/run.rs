//! The copy loop of one fake transfer, on a blocking thread: chunk by chunk at the configured
//! pace, through `<name>.moorline-part`, honouring pause, resume and cancel.

use super::plan::{Item, Plan};
use super::side::Side;
use super::{Control, Jobs, TransferPace};
use crate::sync::{locked, publish};
use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{ConflictPolicy, TransferProgress, TransferSpec, TransferState};
use sha2::{Digest, Sha256};
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, watch};

/// Progress events per transfer are at most this frequent (state changes always go out).
const PUBLISH_EVERY: Duration = Duration::from_millis(250);
/// How often a paused transfer looks at its control again.
const PAUSE_POLL: Duration = Duration::from_millis(10);
/// Setuid and setgid never survive `preserve`.
const SET_ID_BITS: u32 = 0o6000;

enum Stop {
    Cancelled,
    Failed(String),
}

impl From<KError> for Stop {
    fn from(error: KError) -> Self {
        Stop::Failed(error.to_string())
    }
}

pub(super) struct Runner {
    pub(super) id: TransferId,
    pub(super) spec: TransferSpec,
    pub(super) source: Side,
    pub(super) dest: Side,
    pub(super) plan: Plan,
    pub(super) jobs: Jobs,
    pub(super) events: broadcast::Sender<CoreEvent>,
    pub(super) pace: TransferPace,
    pub(super) control: watch::Receiver<Control>,
    pub(super) progress: TransferProgress,
}

impl Runner {
    pub(super) fn run(mut self) {
        let started = Instant::now();
        let mut last_publish = None;
        self.set_state(TransferState::Running, &mut last_publish);
        let state = match self.copy_all(started, &mut last_publish) {
            Ok(()) => TransferState::Done,
            Err(Stop::Cancelled) => TransferState::Cancelled,
            Err(Stop::Failed(error)) => TransferState::Failed { error },
        };
        self.progress.active_files.clear();
        self.set_state(state, &mut last_publish);
    }

    fn copy_all(&mut self, started: Instant, last: &mut Option<Instant>) -> Result<(), Stop> {
        for item in std::mem::take(&mut self.plan.items) {
            self.checkpoint(last)?;
            match item {
                Item::Dir(dst) => self.dest.mkdirs(&dst)?,
                Item::Symlink { target, dst } => self.link(&target, &dst)?,
                Item::File {
                    src,
                    dst,
                    size,
                    mode,
                } => {
                    self.copy_file(&src, &dst, size, mode, started, last)?;
                    self.progress.files_done += 1;
                }
            }
        }
        Ok(())
    }

    /// Waits while paused; stops when cancelled.
    fn checkpoint(&mut self, last: &mut Option<Instant>) -> Result<(), Stop> {
        let mut paused = false;
        loop {
            let control = *self.control.borrow();
            match control {
                Control::Run if paused => {
                    self.set_state(TransferState::Running, last);
                    return Ok(());
                }
                Control::Run => return Ok(()),
                Control::Cancel => return Err(Stop::Cancelled),
                Control::Pause if !paused => {
                    paused = true;
                    self.set_state(TransferState::Paused, last);
                }
                Control::Pause => std::thread::sleep(PAUSE_POLL),
            }
        }
    }

    fn link(&mut self, target: &str, dst: &str) -> Result<(), Stop> {
        if self.dest.meta(dst, false)?.is_some() {
            match self.spec.on_conflict {
                ConflictPolicy::Fail => return Err(Stop::Failed(format!("{dst} already exists"))),
                ConflictPolicy::Overwrite => self.dest.remove(dst)?,
                ConflictPolicy::Skip | ConflictPolicy::Resume | ConflictPolicy::Rename => {
                    return Ok(());
                }
            }
        }
        Ok(self.dest.symlink(target, dst)?)
    }

    fn copy_file(
        &mut self,
        src: &str,
        dst: &str,
        size: u64,
        mode: u32,
        started: Instant,
        last: &mut Option<Instant>,
    ) -> Result<(), Stop> {
        let Some(dst) = self.destination(dst, size)? else {
            self.progress.bytes_done += size;
            return Ok(());
        };
        let data = self.source.read(src)?;
        let part = format!("{dst}.moorline-part");
        let mut offset = self.resume_offset(&part, data.len())?;
        self.progress.bytes_done += offset as u64;
        self.progress.active_files = vec![src.to_owned()];
        let chunk = self.pace.chunk_bytes.max(1);
        while offset < data.len() {
            self.checkpoint(last)?;
            let end = (offset + chunk).min(data.len());
            self.dest.append(&part, &data[offset..end])?;
            self.progress.bytes_done += (end - offset) as u64;
            offset = end;
            self.tick(started, last);
        }
        self.dest.rename(&part, &dst)?;
        if self.spec.preserve {
            self.dest.set_mode(&dst, mode & !SET_ID_BITS)?;
        }
        if self.spec.verify && Sha256::digest(self.dest.read(&dst)?) != Sha256::digest(&data) {
            return Err(Stop::Failed(format!(
                "{dst}: SHA-256 differs after the copy"
            )));
        }
        Ok(())
    }

    /// Where the file goes under the conflict policy; `None` = nothing to copy.
    fn destination(&self, dst: &str, size: u64) -> Result<Option<String>, Stop> {
        let Some(existing) = self.dest.meta(dst, false)? else {
            return Ok(Some(dst.to_owned()));
        };
        Ok(match self.spec.on_conflict {
            ConflictPolicy::Fail => return Err(Stop::Failed(format!("{dst} already exists"))),
            ConflictPolicy::Skip => None,
            ConflictPolicy::Resume if existing.size == size => None,
            ConflictPolicy::Resume | ConflictPolicy::Overwrite => Some(dst.to_owned()),
            ConflictPolicy::Rename => Some(self.free_name(dst)?),
        })
    }

    /// With `Resume`, the length of a usable `.moorline-part`; otherwise a fresh empty part.
    fn resume_offset(&self, part: &str, len: usize) -> Result<usize, Stop> {
        if self.spec.on_conflict == ConflictPolicy::Resume
            && let Some(meta) = self.dest.meta(part, false)?
            && let Ok(have) = usize::try_from(meta.size)
            && have <= len
        {
            return Ok(have);
        }
        self.dest.truncate(part)?;
        Ok(0)
    }

    /// `name (1).ext`, `name (2).ext`… whichever is free first.
    fn free_name(&self, dst: &str) -> Result<String, Stop> {
        let split = dst.rfind(['/', '\\']).map_or(0, |i| i + 1);
        let (dir, file) = dst.split_at(split);
        let (stem, ext) = match file.rfind('.') {
            Some(dot) if dot > 0 => file.split_at(dot),
            _ => (file, ""),
        };
        for n in 1.. {
            let candidate = format!("{dir}{stem} ({n}){ext}");
            if self.dest.meta(&candidate, false)?.is_none() {
                return Ok(candidate);
            }
        }
        Err(Stop::Failed(format!("{dst}: no free name")))
    }

    fn tick(&mut self, started: Instant, last: &mut Option<Instant>) {
        let elapsed = started.elapsed().as_secs_f64().max(1e-3);
        self.progress.bytes_per_sec = (self.progress.bytes_done as f64 / elapsed) as u64;
        let due = last.is_none_or(|at| at.elapsed() >= PUBLISH_EVERY);
        self.store(due, last);
        std::thread::sleep(self.pace.tick);
    }

    fn set_state(&mut self, state: TransferState, last: &mut Option<Instant>) {
        self.progress.state = state;
        self.store(true, last);
    }

    /// Updates the job table; publishes an event when `announce`.
    fn store(&mut self, announce: bool, last: &mut Option<Instant>) {
        if let Some((_, job)) = locked(&self.jobs).iter_mut().find(|(id, _)| *id == self.id) {
            job.progress = self.progress.clone();
        }
        if announce {
            *last = Some(Instant::now());
            publish(&self.events, CoreEvent::Transfer(self.progress.clone()));
        }
    }
}
