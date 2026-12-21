//! [`Job`]: the state and progress of one transfer and its `CoreEvent::Transfer` events.

use crate::sync::{locked, publish};
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferProgress, TransferState};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

mod lifecycle;
mod rate;
#[cfg(test)]
mod tests;

use rate::rate;

/// Progress events of one transfer are at most this frequent; state changes always go out.
const EVENT_EVERY: Duration = Duration::from_millis(250);
/// `bytes_per_sec` while running is measured over about this long.
const RATE_WINDOW: Duration = Duration::from_secs(3);
/// `last_event_ms` before the first event.
const NEVER: u64 = u64::MAX;

pub(crate) struct Job {
    id: TransferId,
    events: broadcast::Sender<CoreEvent>,
    origin: Instant,
    bytes_done: AtomicU64,
    /// Milliseconds after `origin` of the last event, or [`NEVER`].
    last_event_ms: AtomicU64,
    inner: Mutex<JobState>,
}

struct JobState {
    state: TransferState,
    /// A file has started copying: resuming goes back to `Running`, not `Queued`.
    copying: bool,
    files_total: u64,
    files_done: u64,
    bytes_total: u64,
    active: Vec<String>,
    /// The first [`moorline_api::sftp::TRANSFER_SKIPPED_SHOWN`] paths left out, and how many there are.
    skipped: Vec<String>,
    skipped_total: u64,
    /// `(when, bytes_done)` at each event, for the rate.
    samples: VecDeque<(Instant, u64)>,
    running_since: Option<Instant>,
    finished_at: Option<Instant>,
}

fn is_final(state: &TransferState) -> bool {
    matches!(
        state,
        TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled
    )
}

impl Job {
    pub(crate) fn new(id: TransferId, events: broadcast::Sender<CoreEvent>) -> Arc<Self> {
        Arc::new(Self {
            id,
            events,
            origin: Instant::now(),
            bytes_done: AtomicU64::new(0),
            last_event_ms: AtomicU64::new(NEVER),
            inner: Mutex::new(JobState {
                state: TransferState::Queued,
                copying: false,
                files_total: 0,
                files_done: 0,
                bytes_total: 0,
                active: Vec::new(),
                skipped: Vec::new(),
                skipped_total: 0,
                samples: VecDeque::new(),
                running_since: None,
                finished_at: None,
            }),
        })
    }

    pub(crate) fn id(&self) -> TransferId {
        self.id
    }

    pub(crate) fn snapshot(&self) -> TransferProgress {
        let state = locked(&self.inner);
        self.progress_of(&state)
    }

    fn progress_of(&self, state: &JobState) -> TransferProgress {
        let bytes_done = self.bytes_done.load(Ordering::Relaxed);
        TransferProgress {
            id: self.id,
            state: state.state.clone(),
            files_total: state.files_total,
            files_done: state.files_done,
            bytes_total: state.bytes_total,
            bytes_done,
            bytes_per_sec: rate(state, bytes_done),
            active_files: state.active.clone(),
            skipped: state.skipped.clone(),
            skipped_total: state.skipped_total,
        }
    }

    pub(crate) fn is_finished(&self) -> bool {
        is_final(&locked(&self.inner).state)
    }

    /// Publishes the progress; unless `force`, at most once per [`EVENT_EVERY`].
    pub(crate) fn publish(&self, force: bool) {
        let now = u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(NEVER - 1);
        let last = self.last_event_ms.load(Ordering::Relaxed);
        let due = last == NEVER || now.saturating_sub(last) >= EVENT_EVERY.as_millis() as u64;
        if force {
            self.last_event_ms.store(now, Ordering::Relaxed);
        } else if !due
            || self
                .last_event_ms
                .compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed)
                .is_err()
        {
            return;
        }
        let progress = {
            let mut state = locked(&self.inner);
            let bytes = self.bytes_done.load(Ordering::Relaxed);
            state.samples.push_back((Instant::now(), bytes));
            while state
                .samples
                .front()
                .is_some_and(|(at, _)| at.elapsed() > RATE_WINDOW)
            {
                state.samples.pop_front();
            }
            self.progress_of(&state)
        };
        publish(&self.events, CoreEvent::Transfer(progress));
    }

    pub(crate) fn add_bytes(&self, bytes: u64) {
        self.bytes_done.fetch_add(bytes, Ordering::Relaxed);
        self.publish(false);
    }

    /// Takes back bytes counted for chunks that will be copied again.
    pub(crate) fn sub_bytes(&self, bytes: u64) {
        let mut done = self.bytes_done.load(Ordering::Relaxed);
        loop {
            let less = done.saturating_sub(bytes);
            match self.bytes_done.compare_exchange_weak(
                done,
                less,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => return,
                Err(current) => done = current,
            }
        }
    }
}
