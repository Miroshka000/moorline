//! Driving one streamed remote command: stdin in, stdout and stderr into the job's buffers, the
//! exit status out, killed at its timeout or on cancel.

use super::JobState;
use crate::sync::lock;
use moorline_api::ssh::{ExecStream, RemoteProcess};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinHandle};

/// How long output may still arrive after the exit status (a daemon started in the background
/// can keep the pipes open forever).
const DRAIN_GRACE: Duration = Duration::from_secs(2);
/// Read size of the output pumps.
const READ_BYTES: usize = 64 * 1024;

/// How a job's command ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobEnd {
    Exited(Option<i32>),
    TimedOut,
    Cancelled,
}

impl JobEnd {
    /// `ExecOutput::signal` for an end that is not an exit.
    pub fn signal(&self) -> Option<String> {
        match self {
            JobEnd::Exited(_) => None,
            JobEnd::TimedOut => Some("timeout".to_owned()),
            JobEnd::Cancelled => Some("cancelled".to_owned()),
        }
    }

    pub fn exit_code(&self) -> Option<i32> {
        match self {
            JobEnd::Exited(code) => *code,
            JobEnd::TimedOut | JobEnd::Cancelled => None,
        }
    }
}

/// Which buffer of the job a pump fills.
#[derive(Debug, Clone, Copy)]
pub enum Stream {
    Stdout,
    Stderr,
}

/// Kills the remote process if the job is dropped before its command ended.
pub struct KillOnDrop(Option<Arc<dyn RemoteProcess>>);

impl KillOnDrop {
    pub fn new(process: Arc<dyn RemoteProcess>) -> Self {
        Self(Some(process))
    }

    pub fn disarm(&mut self) {
        self.0 = None;
    }
}

impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let (Some(process), Ok(runtime)) = (self.0.take(), tokio::runtime::Handle::try_current())
        else {
            return;
        };
        runtime.spawn(async move {
            if let Err(error) = process.kill().await {
                tracing::warn!(%error, "an abandoned job's process was not killed");
            }
        });
    }
}

/// Runs `stream` to its end: `stdin` is written and closed, output goes to `state`. The command
/// is killed after `timeout` or when `cancel` turns true.
pub async fn drive(
    stream: ExecStream,
    stdin: Option<String>,
    timeout: Duration,
    cancel: watch::Receiver<bool>,
    state: Arc<Mutex<JobState>>,
) -> (JobEnd, Duration) {
    let started = Instant::now();
    let ExecStream {
        stdin: input,
        stdout,
        stderr,
        exit,
        process,
    } = stream;
    let mut guard = KillOnDrop::new(Arc::clone(&process));
    let writer = feed(input, stdin);
    let readers = vec![
        tokio::spawn(pump(stdout, Arc::clone(&state), Stream::Stdout)),
        tokio::spawn(pump(stderr, Arc::clone(&state), Stream::Stderr)),
    ];
    let end = race(async { exit.await.ok().flatten() }, timeout, cancel).await;
    if !matches!(end, JobEnd::Exited(_)) {
        kill(process.as_ref()).await;
    }
    guard.disarm();
    drain(readers).await;
    writer.abort();
    (end, started.elapsed())
}

/// Writes `data` to the command's stdin, then closes it.
fn feed(mut input: Pin<Box<dyn AsyncWrite + Send>>, data: Option<String>) -> JoinHandle<()> {
    tokio::spawn(async move {
        if let Some(data) = data {
            // A command that does not read its stdin closes it early: nothing to report.
            let _unread = input.write_all(data.as_bytes()).await;
        }
        let _closed = input.shutdown().await;
    })
}

/// How the command ends: its exit status, its timeout or a cancel, whichever comes first.
pub(super) async fn race(
    exited: impl Future<Output = Option<i32>>,
    timeout: Duration,
    mut cancel: watch::Receiver<bool>,
) -> JobEnd {
    tokio::select! {
        status = exited => JobEnd::Exited(status),
        () = tokio::time::sleep(timeout) => JobEnd::TimedOut,
        _ = cancel.wait_for(|cancelled| *cancelled) => JobEnd::Cancelled,
    }
}

/// Lets the output pumps finish what is still in flight, for [`DRAIN_GRACE`] at most.
pub(super) async fn drain(readers: Vec<JoinHandle<()>>) {
    let aborts: Vec<_> = readers.iter().map(JoinHandle::abort_handle).collect();
    let _drained = tokio::time::timeout(DRAIN_GRACE, async {
        for reader in readers {
            let _finished = reader.await;
        }
    })
    .await;
    aborts.iter().for_each(AbortHandle::abort);
}

pub(super) async fn kill(process: &dyn RemoteProcess) {
    if let Err(error) = process.kill().await {
        tracing::warn!(%error, "a job's process was not killed");
    }
}

/// Copies one output stream into the job's buffer until EOF.
pub async fn pump(
    mut source: Pin<Box<dyn AsyncRead + Send>>,
    state: Arc<Mutex<JobState>>,
    stream: Stream,
) {
    let mut chunk = vec![0; READ_BYTES];
    loop {
        match source.read(&mut chunk).await {
            Ok(0) => return,
            Err(error) => {
                // The channel went away with its connection; the exit status tells the rest.
                tracing::debug!(%error, "job output ended early");
                return;
            }
            Ok(read) => {
                let mut state = lock(&state);
                match stream {
                    Stream::Stdout => state.stdout.push(&chunk[..read]),
                    Stream::Stderr => state.stderr.push(&chunk[..read]),
                }
            }
        }
    }
}
