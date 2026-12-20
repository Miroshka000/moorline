use super::inner::{Inner, StartMode};
use crate::relay::log_panic;
use moorline_api::ids::{ForwardId, HostId};
use std::sync::Arc;
use tokio::task::JoinSet;
use tracing::{debug, info};

impl Inner {
    /// `host` came online: its saved `auto_start` forwards start under their saved ids. One
    /// that is starting or listening already is left alone; one that failed starts again.
    pub(crate) fn autostart(self: &Arc<Self>, host: HostId) {
        let inner = Arc::clone(self);
        tokio::spawn(async move { inner.start_saved(host).await });
    }

    async fn start_saved(self: Arc<Self>, host: HostId) {
        let saved = match self.hosts.forwards().await {
            Ok(saved) => saved,
            Err(error) => {
                debug!(%host, %error, "saved forwards not read; nothing starts");
                return;
            }
        };
        let mut starts = JoinSet::new();
        for (id, spec) in saved {
            if spec.host != host || !spec.auto_start || !self.clear_for_autostart(id).await {
                continue;
            }
            info!(forward = %id, %host, "starting a saved forward");
            let inner = Arc::clone(&self);
            starts.spawn(async move {
                // A forward that failed once listed is shown as `Failed`; this also covers a
                // saved spec refused before that (invalid, or expired).
                if let Err(error) = inner.start(id, spec, StartMode::Autostart).await {
                    debug!(forward = %id, %error, "saved forward not started");
                }
            });
        }
        while let Some(finished) = starts.join_next().await {
            log_panic(finished);
        }
    }

    /// Whether the saved forward `id` may start; a failed one is closed first. Two autostarts
    /// racing past this both try `start`, and the table lets only one of them list `id`.
    async fn clear_for_autostart(&self, id: ForwardId) -> bool {
        if let Some(failed) = self.registry.take_failed(id) {
            self.teardown(failed).await;
            return true;
        }
        !self.registry.is_listed(id)
    }
}
