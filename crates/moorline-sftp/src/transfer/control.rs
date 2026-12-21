//! Pause, resume and cancel as seen by the tasks of one transfer.

use super::slots::{FileSlot, FileSlots, SlotHold};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use tokio::sync::watch;

/// What the user wants a transfer to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Control {
    Run,
    Pause,
    Cancel,
}

/// A transfer's view of its [`Control`]. Tasks call [`ControlRx::proceed`] before each new
/// piece of work: requests already sent finish, nothing new starts while paused. A file's view
/// also holds the file's slot ([`ControlRx::with_slot`]): it is given back while paused, so a
/// paused transfer never keeps other transfers waiting.
#[derive(Clone)]
pub(crate) struct ControlRx {
    rx: watch::Receiver<Control>,
    slot: Option<Arc<SlotHold>>,
}

impl ControlRx {
    pub(crate) fn new(rx: watch::Receiver<Control>) -> Self {
        Self { rx, slot: None }
    }

    /// This view for one file that runs in `slot`.
    pub(crate) fn with_slot(&self, slots: &Arc<FileSlots>, slot: FileSlot) -> Self {
        Self {
            rx: self.rx.clone(),
            slot: Some(Arc::new(SlotHold::new(Arc::clone(slots), slot))),
        }
    }

    /// Returns at once while running (once the file has its slot back after a pause), waits
    /// while paused, fails with `KError::Cancelled` once cancelled (or when the engine is gone).
    pub(crate) async fn proceed(&mut self) -> KResult<()> {
        loop {
            let state = *self.rx.borrow_and_update();
            match (state, self.slot.clone()) {
                (Control::Run, None) => return Ok(()),
                (Control::Run, Some(hold)) => tokio::select! {
                    () = hold.ensure() => return Ok(()),
                    changed = self.rx.changed() => {
                        changed.map_err(|_| KError::Cancelled)?;
                        continue;
                    }
                },
                (Control::Cancel, _) => return Err(KError::Cancelled),
                (Control::Pause, hold) => {
                    if let Some(hold) = hold {
                        hold.release().await;
                    }
                }
            }
            self.rx.changed().await.map_err(|_| KError::Cancelled)?;
        }
    }

    /// A slot of `slots` taken while running: a transfer paused while it waits takes none.
    pub(crate) async fn acquire(&mut self, slots: &Arc<FileSlots>) -> KResult<FileSlot> {
        loop {
            self.proceed().await?;
            tokio::select! {
                slot = slots.acquire() => {
                    if *self.rx.borrow() == Control::Run {
                        return Ok(slot);
                    }
                }
                changed = self.rx.changed() => changed.map_err(|_| KError::Cancelled)?,
            }
        }
    }

    /// Resolves once the transfer is cancelled.
    pub(crate) async fn cancelled(&mut self) {
        loop {
            if *self.rx.borrow_and_update() == Control::Cancel {
                return;
            }
            if self.rx.changed().await.is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transfer::slots::fixed_slots;
    use std::time::Duration;

    const SHORT: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn a_paused_file_gives_its_slot_back_until_resumed() {
        let slots = fixed_slots(1);
        let (tx, rx) = watch::channel(Control::Run);
        let transfer = ControlRx::new(rx);
        let mut file = transfer.with_slot(&slots, slots.acquire().await);
        file.proceed().await.unwrap();
        tx.send_replace(Control::Pause);
        // The task hands the view back: dropping it would free the slot.
        let paused = tokio::spawn(async move { file.proceed().await.map(|()| file) });
        let other = tokio::time::timeout(Duration::from_secs(1), slots.acquire())
            .await
            .expect("another transfer gets the paused file's slot");
        tx.send_replace(Control::Run);
        tokio::time::sleep(SHORT).await;
        assert!(!paused.is_finished(), "the resumed file waits for a slot");
        drop(other);
        let _file = tokio::time::timeout(Duration::from_secs(1), paused)
            .await
            .expect("the freed slot goes to the resumed file")
            .unwrap()
            .unwrap();
        let more = tokio::time::timeout(SHORT, slots.acquire()).await;
        assert!(more.is_err(), "the resumed file holds the only slot again");
    }

    #[tokio::test]
    async fn a_transfer_paused_while_waiting_takes_no_slot() {
        let slots = fixed_slots(1);
        let busy = slots.acquire().await;
        let (tx, rx) = watch::channel(Control::Run);
        let mut transfer = ControlRx::new(rx);
        let waiting = tokio::spawn({
            let slots = Arc::clone(&slots);
            async move { transfer.acquire(&slots).await.map(drop) }
        });
        tokio::time::sleep(SHORT).await;
        tx.send_replace(Control::Pause);
        tokio::time::sleep(SHORT).await;
        drop(busy);
        let other = tokio::time::timeout(Duration::from_secs(1), slots.acquire())
            .await
            .expect("the paused transfer left the freed slot alone");
        assert!(!waiting.is_finished());
        drop(other);
        tx.send_replace(Control::Run);
        tokio::time::timeout(Duration::from_secs(1), waiting)
            .await
            .expect("a resumed transfer takes a slot")
            .unwrap()
            .unwrap();
    }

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
