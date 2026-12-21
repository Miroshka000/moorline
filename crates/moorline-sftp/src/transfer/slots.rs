//! [`FileSlots`]: how many files copy at once over all transfers (`Settings::parallel_files`).

use crate::sync::locked;
use moorline_api::settings::SettingsStore;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// A waiting file looks at the setting again this often, so a raised limit applies at once.
const RECHECK_EVERY: Duration = Duration::from_secs(1);

pub(crate) struct FileSlots {
    settings: Arc<dyn SettingsStore>,
    active: Mutex<usize>,
    freed: Notify,
}

impl FileSlots {
    pub(crate) fn new(settings: Arc<dyn SettingsStore>) -> Arc<Self> {
        Arc::new(Self {
            settings,
            active: Mutex::new(0),
            freed: Notify::new(),
        })
    }

    /// Waits for a free slot; the slot is given back when the guard is dropped.
    pub(crate) async fn acquire(self: &Arc<Self>) -> FileSlot {
        loop {
            // Created before looking, so a slot freed in between still wakes this waiter.
            let freed = self.freed.notified();
            {
                let limit = self.settings.get().parallel_files() as usize;
                let mut active = locked(&self.active);
                if *active < limit {
                    *active += 1;
                    return FileSlot(Arc::clone(self));
                }
            }
            let _woken_or_recheck = tokio::time::timeout(RECHECK_EVERY, freed).await;
        }
    }
}

/// One file copying.
pub(crate) struct FileSlot(Arc<FileSlots>);

impl Drop for FileSlot {
    fn drop(&mut self) {
        {
            let mut active = locked(&self.0.active);
            *active = active.saturating_sub(1);
        }
        self.0.freed.notify_waiters();
    }
}

/// The slot of one file, given back while its transfer is paused and taken again on resume.
pub(crate) struct SlotHold {
    slots: Arc<FileSlots>,
    held: tokio::sync::Mutex<Option<FileSlot>>,
}

impl SlotHold {
    pub(crate) fn new(slots: Arc<FileSlots>, slot: FileSlot) -> Self {
        Self {
            slots,
            held: tokio::sync::Mutex::new(Some(slot)),
        }
    }

    /// Returns once the file has a slot, waiting for one if it gave its slot back.
    pub(crate) async fn ensure(&self) {
        let mut held = self.held.lock().await;
        if held.is_none() {
            *held = Some(self.slots.acquire().await);
        }
    }

    /// Gives the slot back until the next [`SlotHold::ensure`].
    pub(crate) async fn release(&self) {
        drop(self.held.lock().await.take());
    }
}

/// Slots for `parallel_files` files, for tests.
#[cfg(test)]
pub(crate) fn fixed_slots(parallel_files: u32) -> Arc<FileSlots> {
    struct Fixed(u32);

    #[async_trait::async_trait]
    impl SettingsStore for Fixed {
        fn get(&self) -> moorline_api::settings::Settings {
            moorline_api::settings::Settings {
                transfer_parallel_files: self.0,
                ..Default::default()
            }
        }

        async fn update(
            &self,
            _settings: moorline_api::settings::Settings,
        ) -> moorline_api::KResult<()> {
            Ok(())
        }
    }

    FileSlots::new(Arc::new(Fixed(parallel_files)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn at_most_the_setting_run_at_once() {
        let slots = fixed_slots(2);
        let a = slots.acquire().await;
        let _b = slots.acquire().await;
        let third = tokio::time::timeout(Duration::from_millis(50), slots.acquire()).await;
        assert!(third.is_err(), "a third file waits");
        let waiter = tokio::spawn({
            let slots = Arc::clone(&slots);
            async move { slots.acquire().await }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        drop(a);
        let _c = tokio::time::timeout(Duration::from_millis(500), waiter)
            .await
            .expect("a freed slot wakes the waiter")
            .unwrap();
    }
}
