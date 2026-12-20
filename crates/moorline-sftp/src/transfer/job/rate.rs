//! `bytes_per_sec` of a job.

use super::{JobState, is_final};
use moorline_api::sftp::TransferState;
use std::time::Duration;

/// Bytes per second: over the last `RATE_WINDOW` while running, over the whole run when
/// finished, zero while queued or paused.
pub(super) fn rate(state: &JobState, bytes_done: u64) -> u64 {
    let per_sec = |bytes: u64, elapsed: Duration| {
        let secs = elapsed.as_secs_f64();
        if secs > 0.0 {
            (bytes as f64 / secs) as u64
        } else {
            0
        }
    };
    match (&state.state, state.running_since, state.finished_at) {
        (TransferState::Running, Some(since), _) => match state.samples.front() {
            Some((at, bytes)) if *at >= since => {
                per_sec(bytes_done.saturating_sub(*bytes), at.elapsed())
            }
            _ => per_sec(bytes_done, since.elapsed()),
        },
        (state, Some(since), Some(end)) if is_final(state) => {
            per_sec(bytes_done, end.saturating_duration_since(since))
        }
        _ => 0,
    }
}
