use super::Job;
use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TRANSFER_SKIPPED_SHOWN, TransferProgress, TransferState};
use std::sync::Arc;
use tokio::sync::broadcast;

fn job() -> (Arc<Job>, broadcast::Receiver<CoreEvent>) {
    let (events, rx) = broadcast::channel(64);
    (Job::new(TransferId::new(), events), rx)
}

fn drain(rx: &mut broadcast::Receiver<CoreEvent>) -> Vec<TransferProgress> {
    let mut out = Vec::new();
    while let Ok(CoreEvent::Transfer(progress)) = rx.try_recv() {
        out.push(progress);
    }
    out
}

#[test]
fn progress_events_are_rate_limited_but_state_changes_are_not() {
    let (job, mut rx) = job();
    job.publish(true);
    job.file_started("/a");
    for _ in 0..100 {
        job.add_bytes(10);
    }
    job.file_finished("/a", true);
    job.finish(Ok(()));
    let events = drain(&mut rx);
    let states: Vec<_> = events.iter().map(|p| p.state.clone()).collect();
    assert_eq!(
        states,
        [
            TransferState::Queued,
            TransferState::Running,
            TransferState::Done
        ]
    );
    let done = events.last().unwrap();
    assert_eq!((done.bytes_done, done.files_done), (1000, 1));
    assert!(done.active_files.is_empty());
}

#[test]
fn pause_and_resume_track_whether_copying_began() {
    let (job, _rx) = job();
    assert!(job.pause());
    assert_eq!(job.snapshot().state, TransferState::Paused);
    assert!(job.resume());
    assert_eq!(job.snapshot().state, TransferState::Queued);
    job.file_started("/a");
    assert!(job.pause());
    assert!(job.resume());
    assert_eq!(job.snapshot().state, TransferState::Running);
    job.finish(Err(KError::Cancelled));
    assert_eq!(job.snapshot().state, TransferState::Cancelled);
    assert!(!job.pause() && !job.resume() && job.is_finished());
}

#[test]
fn failures_keep_the_message_and_retries_take_bytes_back() {
    let (job, _rx) = job();
    job.add_bytes(100);
    job.sub_bytes(30);
    job.sub_bytes(500);
    assert_eq!(job.snapshot().bytes_done, 0);
    job.finish(Err(KError::Disconnected));
    let state = job.snapshot().state;
    assert!(matches!(state, TransferState::Failed { error } if error == "disconnected"));
}

#[test]
fn progress_shows_the_first_skipped_paths_and_counts_all() {
    let (job, _rx) = job();
    let skipped: Vec<String> = (0..TRANSFER_SKIPPED_SHOWN + 5)
        .map(|n| format!("/srv/link-{n}"))
        .collect();
    job.set_totals(1, 10, skipped);
    let progress = job.snapshot();
    assert_eq!(progress.skipped.len(), TRANSFER_SKIPPED_SHOWN);
    assert_eq!(progress.skipped[0], "/srv/link-0");
    assert_eq!(progress.skipped_total, TRANSFER_SKIPPED_SHOWN as u64 + 5);
}
