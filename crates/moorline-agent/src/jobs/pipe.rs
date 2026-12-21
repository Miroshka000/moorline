//! Two streamed commands on two hosts joined by a pipe through this machine
//! (`docker save | docker load`), memory bounded by the copy buffer.

use super::run::{KillOnDrop, Stream, drain, kill, pump, race};
use super::{JobEnd, JobState};
use moorline_api::ssh::{ExecStream, RemoteProcess};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::{oneshot, watch};
use tokio::task::JoinHandle;

/// Runs `source | sink` to its end. The sink's stdout and both stderr go to `state`. The end is
/// the source's exit when it failed, the sink's otherwise. Both are killed after `timeout` or
/// when `cancel` turns true.
pub async fn drive_pipe(
    source: ExecStream,
    sink: ExecStream,
    timeout: Duration,
    cancel: watch::Receiver<bool>,
    state: Arc<Mutex<JobState>>,
) -> (JobEnd, Duration) {
    let started = Instant::now();
    let processes = [Arc::clone(&source.process), Arc::clone(&sink.process)];
    let mut guards = processes.clone().map(KillOnDrop::new);
    let mut source_in = source.stdin;
    // The source reads nothing.
    let _closed = source_in.shutdown().await;
    let copy = connect(source.stdout, sink.stdin);
    let readers = vec![
        tokio::spawn(pump(source.stderr, Arc::clone(&state), Stream::Stderr)),
        tokio::spawn(pump(sink.stdout, Arc::clone(&state), Stream::Stdout)),
        tokio::spawn(pump(sink.stderr, Arc::clone(&state), Stream::Stderr)),
    ];
    let exited = pipe_status(source.exit, sink.exit, processes.clone());
    let end = race(exited, timeout, cancel).await;
    if !matches!(end, JobEnd::Exited(_)) {
        for process in &processes {
            kill(process.as_ref()).await;
        }
    }
    guards.iter_mut().for_each(KillOnDrop::disarm);
    drain(readers).await;
    copy.abort();
    (end, started.elapsed())
}

/// Copies the source's stdout into the sink's stdin, then closes it.
fn connect(
    mut from: Pin<Box<dyn AsyncRead + Send>>,
    mut to: Pin<Box<dyn AsyncWrite + Send>>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        if let Err(error) = tokio::io::copy(&mut from, &mut to).await {
            tracing::debug!(%error, "a pipe between hosts ended early");
        }
        let _closed = to.shutdown().await;
    })
}

/// The exit of the pipe: whichever side fails first is reported, and the other side is killed
/// (a source with no reader, or a sink with cut input, would wait until the timeout). When both
/// succeed it is the sink's exit.
async fn pipe_status(
    mut source: oneshot::Receiver<Option<i32>>,
    mut sink: oneshot::Receiver<Option<i32>>,
    [source_process, sink_process]: [Arc<dyn RemoteProcess>; 2],
) -> Option<i32> {
    tokio::select! {
        status = &mut source => {
            let source_status = status.ok().flatten();
            if source_status != Some(0) {
                kill(sink_process.as_ref()).await;
            }
            let sink_status = sink.await.ok().flatten();
            if source_status == Some(0) { sink_status } else { source_status }
        }
        status = &mut sink => {
            let sink_status = status.ok().flatten();
            if sink_status != Some(0) {
                kill(source_process.as_ref()).await;
            }
            let source_status = source.await.ok().flatten();
            if sink_status == Some(0) && source_status != Some(0) {
                source_status
            } else {
                sink_status
            }
        }
    }
}
