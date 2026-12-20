use super::follow::follow_sessions;
use super::inner::{Inner, StartMode};
use crate::deps::ForwardDeps;
use async_trait::async_trait;
use moorline_api::forward::{ForwardInfo, ForwardManager, ForwardSpec};
use moorline_api::ids::ForwardId;
use moorline_api::{KError, KResult};
use std::sync::Arc;
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

/// [`ForwardManager`] over the core's `SessionManager`.
///
/// - `open` connects to the host (a live session is shared), listens, and returns once the
///   forward is `Listening`; a forward that cannot start leaves `list()` and `open` fails.
/// - `close` stops listening, cuts the forward's connections, cancels a `-R` listener on the
///   server and releases the session.
/// - A forward closes itself at `expires_at`. One opened by an agent (`created_by`) always has
///   an `expires_at`, at most `MAX_FORWARD_TTL_MINUTES` away (`DEFAULT_FORWARD_TTL_MINUTES`
///   when the spec named none).
/// - Across a reconnect `-L`/`-D` keep listening (new connections wait for the session) and
///   `-R` is requested again. When the session ends, the forward stays listed as `Failed`.
/// - When a host comes online (its first live session), its saved `auto_start` forwards start
///   under their saved ids; failed ones start again.
/// - Counters: `bytes_in` came from the server, `bytes_out` went to it.
pub struct SshForwardManager {
    inner: Arc<Inner>,
    follower: JoinHandle<()>,
}

impl SshForwardManager {
    /// Starts following session events. Call inside a tokio runtime: `Internal` otherwise.
    pub fn new(deps: ForwardDeps) -> KResult<Self> {
        let runtime = Handle::try_current().map_err(|_| {
            KError::Internal("SshForwardManager::new needs a tokio runtime".to_owned())
        })?;
        let events = deps.events.subscribe();
        let inner = Arc::new(Inner::new(deps));
        let follower = runtime.spawn(follow_sessions(Arc::clone(&inner), events));
        Ok(Self { inner, follower })
    }
}

impl Drop for SshForwardManager {
    /// Every listener closes and every task stops; nothing new starts.
    fn drop(&mut self) {
        self.follower.abort();
        for removed in self.inner.registry.close_all() {
            removed.abort();
        }
    }
}

#[async_trait]
impl ForwardManager for SshForwardManager {
    async fn open(&self, spec: ForwardSpec) -> KResult<ForwardId> {
        self.inner.hosts.host(spec.host).await?;
        let inner = Arc::clone(&self.inner);
        let id = ForwardId::new();
        // A task of its own, so a caller that stops waiting cannot leave a half-started
        // forward behind: it finishes starting and can be closed from `list()`.
        let started = tokio::spawn(async move { inner.start(id, spec, StartMode::Open).await });
        match started.await {
            Ok(started) => started,
            Err(error) => {
                // The start died halfway (a bug): nothing of it may stay listed.
                let _was_listed = self.close(id).await;
                Err(KError::Internal(format!("starting a forward: {error}")))
            }
        }
    }

    async fn close(&self, id: ForwardId) -> KResult<()> {
        let removed = self
            .inner
            .registry
            .take(id)
            .ok_or_else(|| KError::NotFound(format!("forward {id}")))?;
        self.inner.teardown(removed).await;
        Ok(())
    }

    fn list(&self) -> Vec<ForwardInfo> {
        self.inner.registry.list()
    }
}
