//! The state changes of a [`Job`]: totals, files starting and ending, pause, resume, the end.

use super::Job;
use crate::sync::locked;
use moorline_api::KError;
use moorline_api::sftp::{TRANSFER_SKIPPED_SHOWN, TransferState};
use std::time::Instant;

impl Job {
    pub(crate) fn set_totals(&self, files: u64, bytes: u64, mut skipped: Vec<String>) {
        {
            let mut state = locked(&self.inner);
            state.files_total = files;
            state.bytes_total = bytes;
            state.skipped_total = skipped.len() as u64;
            skipped.truncate(TRANSFER_SKIPPED_SHOWN);
            state.skipped = skipped;
        }
        self.publish(false);
    }

    /// The transfer does real work now: `Queued` → `Running`.
    pub(crate) fn start_running(&self) {
        let changed = {
            let mut state = locked(&self.inner);
            state.copying = true;
            let queued = state.state == TransferState::Queued;
            if queued {
                state.state = TransferState::Running;
                state.running_since = Some(Instant::now());
            }
            queued
        };
        if changed {
            self.publish(true);
        }
    }

    pub(crate) fn file_started(&self, path: &str) {
        self.start_running();
        locked(&self.inner).active.push(path.to_owned());
        self.publish(false);
    }

    /// The file at `path` stopped copying; `done` counts it as copied.
    pub(crate) fn file_finished(&self, path: &str, done: bool) {
        {
            let mut state = locked(&self.inner);
            if let Some(index) = state.active.iter().position(|p| p == path) {
                state.active.remove(index);
            }
            if done {
                state.files_done += 1;
            }
        }
        self.publish(false);
    }

    /// A file needed no copy (`Skip`, or `Resume` found it complete).
    pub(crate) fn file_not_copied(&self, bytes: u64) {
        locked(&self.inner).files_done += 1;
        self.add_bytes(bytes);
    }

    /// `Queued`/`Running` → `Paused`. False when the transfer has already finished.
    pub(crate) fn pause(&self) -> bool {
        let paused = {
            let mut state = locked(&self.inner);
            match state.state {
                TransferState::Queued | TransferState::Running => {
                    state.state = TransferState::Paused;
                    Some(true)
                }
                TransferState::Paused => Some(false),
                _ => None,
            }
        };
        if paused == Some(true) {
            self.publish(true);
        }
        paused.is_some()
    }

    /// `Paused` → back to `Running` (or `Queued` if nothing started yet). False when finished.
    pub(crate) fn resume(&self) -> bool {
        let resumed = {
            let mut state = locked(&self.inner);
            match state.state {
                TransferState::Paused => {
                    state.state = if state.copying {
                        TransferState::Running
                    } else {
                        TransferState::Queued
                    };
                    Some(true)
                }
                TransferState::Queued | TransferState::Running => Some(false),
                _ => None,
            }
        };
        if resumed == Some(true) {
            self.publish(true);
        }
        resumed.is_some()
    }

    /// The final state from the runner's result.
    pub(crate) fn finish(&self, result: Result<(), KError>) {
        {
            let mut state = locked(&self.inner);
            state.state = match result {
                Ok(()) => TransferState::Done,
                Err(KError::Cancelled) => TransferState::Cancelled,
                Err(error) => TransferState::Failed {
                    error: error.to_string(),
                },
            };
            state.active.clear();
            state.finished_at = Some(Instant::now());
            state.running_since.get_or_insert(self.origin);
        }
        self.publish(true);
    }
}
