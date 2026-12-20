use crate::sync::{locked, publish};
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::settings::{Settings, SettingsStore};
use std::sync::Mutex;
use tokio::sync::broadcast;

/// In-memory [`SettingsStore`]: `update` keeps the value and publishes `SettingsChanged`.
pub struct FakeSettingsStore {
    settings: Mutex<Settings>,
    events: broadcast::Sender<CoreEvent>,
}

impl FakeSettingsStore {
    pub fn new(settings: Settings, events: broadcast::Sender<CoreEvent>) -> Self {
        Self {
            settings: Mutex::new(settings),
            events,
        }
    }
}

#[async_trait]
impl SettingsStore for FakeSettingsStore {
    fn get(&self) -> Settings {
        locked(&self.settings).clone()
    }

    async fn update(&self, settings: Settings) -> KResult<()> {
        *locked(&self.settings) = settings;
        publish(&self.events, CoreEvent::SettingsChanged);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::settings::ThemeMode;

    #[tokio::test]
    async fn update_keeps_the_value_and_announces_it() {
        let (events, mut rx) = broadcast::channel(8);
        let store = FakeSettingsStore::new(Settings::default(), events);
        let mut dark = store.get();
        dark.theme = ThemeMode::Dark;
        store.update(dark.clone()).await.unwrap();
        assert_eq!(store.get(), dark);
        assert!(matches!(
            rx.recv().await.unwrap(),
            CoreEvent::SettingsChanged
        ));
    }
}
