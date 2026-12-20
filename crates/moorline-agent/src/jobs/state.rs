use super::{JobEnd, StreamBuffer};
use moorline_api::ssh::ExecOutput;
use std::time::Duration;

/// What a job has produced so far.
#[derive(Debug, Default)]
pub struct JobState {
    pub stdout: StreamBuffer,
    pub stderr: StreamBuffer,
    /// How and after how long it ended; `None` while it runs.
    pub end: Option<(JobEnd, Duration)>,
}

/// Stdout and stderr are filled only with `with_text`; `truncated` tells that output was dropped.
pub fn output(state: &JobState, end: &JobEnd, took: Duration, with_text: bool) -> ExecOutput {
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
