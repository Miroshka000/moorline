use super::table::Removed;
use crate::relay::log_panic;
use crate::remote::CANCEL_TIMEOUT;
use moorline_api::ssh::SessionLease;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// How long a stopping runner may take: it cancels a `-R` listener on the server first.
const STOP_GRACE: Duration = Duration::from_secs(CANCEL_TIMEOUT.as_secs() + 1);

/// The runner of a started forward and the session lease it works on.
pub(crate) struct Running {
    lease: SessionLease,
    /// Dropping it tells the runner to stop.
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl Running {
    pub(crate) fn new(
        lease: SessionLease,
        stop: oneshot::Sender<()>,
        task: JoinHandle<()>,
    ) -> Self {
        Self { lease, stop, task }
    }

    /// Stops the runner and waits until its listener and connections are closed; a runner that
    /// takes longer than [`STOP_GRACE`] is aborted. The session lease goes last.
    pub(crate) async fn shutdown(self) {
        let Self {
            lease,
            stop,
            mut task,
        } = self;
        drop(stop);
        match timeout(STOP_GRACE, &mut task).await {
            Ok(finished) => log_panic(finished),
            Err(_) => {
                task.abort();
                log_panic(task.await);
            }
        }
        drop(lease);
    }

    /// Stops the runner without waiting (the manager is dropped).
    pub(crate) fn abort(self) {
        self.task.abort();
    }
}

impl Removed {
    /// Stops what still runs for the forward: its expiry timer and its runner.
    pub(crate) async fn finish(self) {
        if let Some(expiry) = self.expiry {
            expiry.abort();
        }
        if let Some(running) = self.running {
            running.shutdown().await;
        }
    }

    /// Like [`Self::finish`] without waiting.
    pub(crate) fn abort(self) {
        if let Some(expiry) = self.expiry {
            expiry.abort();
        }
        if let Some(running) = self.running {
            running.abort();
        }
    }
}
