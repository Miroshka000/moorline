//! Pause, resume and cancel as seen by the tasks of one transfer.

use moorline_api::{KError, KResult};
use tokio::sync::watch;

/// What the user wants a transfer to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    Run,
    Pause,
    Cancel,
}

/// A transfer's view of its [`Control`]. Tasks call [`ControlRx::proceed`] before each new
/// piece of work: requests already sent finish, nothing new starts while paused.
#[derive(Clone)]
pub(crate) struct ControlRx(watch::Receiver<Control>);

impl ControlRx {
    pub(crate) fn new(rx: watch::Receiver<Control>) -> Self {
        Self(rx)
    }

    /// Returns at once while running, waits while paused, fails with `KError::Cancelled`
    /// once cancelled (or when the engine is gone).
    pub(crate) async fn proceed(&mut self) -> KResult<()> {
        loop {
            match *self.0.borrow_and_update() {
                Control::Run => return Ok(()),
                Control::Cancel => return Err(KError::Cancelled),
                Control::Pause => {}
            }
            if self.0.changed().await.is_err() {
                return Err(KError::Cancelled);
            }
        }
    }

    /// Resolves once the transfer is cancelled.
    pub(crate) async fn cancelled(&mut self) {
        loop {
            if *self.0.borrow_and_update() == Control::Cancel {
                return;
            }
            if self.0.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn pause_holds_until_resume_and_cancel_stops() {
        let (tx, rx) = watch::channel(Control::Run);
        let mut control = ControlRx::new(rx);
        control.proceed().await.unwrap();
        tx.send_replace(Control::Pause);
        let mut paused = control.clone();
        let held = tokio::time::timeout(Duration::from_millis(50), paused.proceed()).await;
        assert!(held.is_err(), "paused work waits");
        tx.send_replace(Control::Run);
        paused.proceed().await.unwrap();
        tx.send_replace(Control::Cancel);
        assert!(matches!(control.proceed().await, Err(KError::Cancelled)));
        control.cancelled().await;
        drop(tx);
        let mut orphan = paused.clone();
        assert!(orphan.proceed().await.is_err(), "no engine, no work");
    }
}
