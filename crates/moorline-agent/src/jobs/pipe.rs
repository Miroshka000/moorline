//! Two streamed commands on two hosts joined by a pipe through this machine
//! (`docker save | docker load`), memory bounded by the copy buffer.

use super::run::{DRAIN_GRACE, KillOnDrop, Stream, kill, pump};
use super::{JobEnd, JobState};
use moorline_api::ssh::ExecStream;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

/// Runs `source | sink` to its end. The sink's stdout and both stderr go to `state`. The end is
/// the source's exit when it failed, the sink's otherwise. Both are killed after `timeout` or
/// when `cancel` turns true.
pub async fn drive_pipe(
    source: ExecStream,
    sink: ExecStream,
    timeout: Duration,
    mut cancel: watch::Receiver<bool>,
    state: Arc<Mutex<JobState>>,
) -> (JobEnd, Duration) {
    let started = Instant::now();
    let ExecStream {
        stdin: mut source_in,
        stdout: source_out,
        stderr: source_err,
        exit: source_exit,
        process: source_process,
    } = source;
    let ExecStream {
        stdin: mut sink_in,
        stdout: sink_out,
        stderr: sink_err,
        exit: sink_exit,
        process: sink_process,
    } = sink;
    let mut guards = [
        KillOnDrop::new(Arc::clone(&source_process)),
        KillOnDrop::new(Arc::clone(&sink_process)),
    ];
    // The source reads nothing.
    let _closed = source_in.shutdown().await;
    let copy = tokio::spawn(async move {
        let mut source_out = source_out;
        if let Err(error) = tokio::io::copy(&mut source_out, &mut sink_in).await {
            tracing::debug!(%error, "image pipe ended early");
        }
        let _closed = sink_in.shutdown().await;
    });
    let readers = [
        tokio::spawn(pump(source_err, Arc::clone(&state), Stream::Stderr)),
        tokio::spawn(pump(sink_out, Arc::clone(&state), Stream::Stdout)),
        tokio::spawn(pump(sink_err, Arc::clone(&state), Stream::Stderr)),
    ];
    let sink_killer = Arc::clone(&sink_process);
    let both = async move {
        let source_status = source_exit.await.ok().flatten();
        if source_status != Some(0) {
            kill(sink_killer.as_ref()).await;
        }
        let sink_status = sink_exit.await.ok().flatten();
        if source_status == Some(0) {
            sink_status
        } else {
            source_status
        }
    };
    let end = tokio::select! {
        status = both => JobEnd::Exited(status),
        () = tokio::time::sleep(timeout) => JobEnd::TimedOut,
        _ = cancel.wait_for(|cancelled| *cancelled) => JobEnd::Cancelled,
    };
    if !matches!(end, JobEnd::Exited(_)) {
        kill(source_process.as_ref()).await;
        kill(sink_process.as_ref()).await;
    }
    guards.iter_mut().for_each(KillOnDrop::disarm);
    let aborts: Vec<_> = readers.iter().map(|r| r.abort_handle()).collect();
    let _drained = tokio::time::timeout(DRAIN_GRACE, async {
        for reader in readers {
            let _finished = reader.await;
        }
    })
    .await;
    aborts.iter().for_each(|a| a.abort());
    copy.abort();
    (end, started.elapsed())
}
