use crate::sync::{locked, publish};
use async_trait::async_trait;
use chrono::Utc;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ids::ForwardId;
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use std::sync::{Arc, Mutex};

/// First port handed out when a forward asks for port 0.
const FIRST_FAKE_PORT: u16 = 40_000;

/// [`ForwardManager`] that opens no sockets: a forward is `Listening` at once (port 0 gets a
/// made-up port), closes on `close` or at `expires_at`, and publishes `ForwardState` events.
/// [`Self::record_traffic`] fills the counters for UI work.
pub struct FakeForwardManager {
    inner: Arc<Inner>,
}

struct Inner {
    hosts: Arc<dyn HostStore>,
    events: tokio::sync::broadcast::Sender<CoreEvent>,
    forwards: Mutex<Vec<ForwardInfo>>,
    next_port: Mutex<u16>,
}

impl FakeForwardManager {
    pub fn new(
        hosts: Arc<dyn HostStore>,
        events: tokio::sync::broadcast::Sender<CoreEvent>,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                hosts,
                events,
                forwards: Mutex::new(Vec::new()),
                next_port: Mutex::new(FIRST_FAKE_PORT),
            }),
        }
    }

    /// A listening forward without events or checks, for seeding a fake core. Returns its port.
    pub fn insert_listening(&self, id: ForwardId, spec: ForwardSpec) -> u16 {
        let bound_port = self.inner.port_for(&spec.kind);
        locked(&self.inner.forwards).push(ForwardInfo {
            id,
            spec,
            state: ForwardState::Listening { bound_port },
            active_connections: 0,
            bytes_in: 0,
            bytes_out: 0,
        });
        bound_port
    }

    /// Sets the counters of a forward, as if traffic went through it.
    pub fn record_traffic(
        &self,
        id: ForwardId,
        connections: u32,
        bytes_in: u64,
        bytes_out: u64,
    ) -> KResult<()> {
        let mut forwards = locked(&self.inner.forwards);
        let info = forwards
            .iter_mut()
            .find(|info| info.id == id)
            .ok_or_else(|| missing(id))?;
        info.active_connections = connections;
        info.bytes_in = bytes_in;
        info.bytes_out = bytes_out;
        Ok(())
    }
}

fn missing(id: ForwardId) -> KError {
    KError::NotFound(format!("forward {id}"))
}

impl Inner {
    fn port_for(&self, kind: &ForwardKind) -> u16 {
        let asked = match kind {
            ForwardKind::Local { bind_port, .. }
            | ForwardKind::Remote { bind_port, .. }
            | ForwardKind::Dynamic { bind_port, .. } => *bind_port,
        };
        if asked != 0 {
            return asked;
        }
        let mut next = locked(&self.next_port);
        *next = next.wrapping_add(1).max(FIRST_FAKE_PORT);
        *next
    }

    fn state(&self, forward: ForwardId, state: ForwardState) {
        publish(&self.events, CoreEvent::ForwardState { forward, state });
    }

    fn close(&self, id: ForwardId) -> KResult<()> {
        let mut forwards = locked(&self.forwards);
        let index = forwards
            .iter()
            .position(|info| info.id == id)
            .ok_or_else(|| missing(id))?;
        forwards.remove(index);
        drop(forwards);
        self.state(id, ForwardState::Stopped);
        Ok(())
    }
}

#[async_trait]
impl ForwardManager for FakeForwardManager {
    async fn open(&self, spec: ForwardSpec) -> KResult<ForwardId> {
        self.inner.hosts.host(spec.host).await?;
        if spec.expires_at.is_some_and(|at| at <= Utc::now()) {
            return Err(KError::Invalid("expires_at is in the past".into()));
        }
        let id = ForwardId::new();
        self.inner.state(id, ForwardState::Starting);
        let expires_at = spec.expires_at;
        let bound_port = self.insert_listening(id, spec);
        self.inner.state(id, ForwardState::Listening { bound_port });
        if let Some(at) = expires_at {
            let inner = Arc::clone(&self.inner);
            let wait = (at - Utc::now()).to_std().unwrap_or_default();
            tokio::spawn(async move {
                tokio::time::sleep(wait).await;
                // Closed by hand in the meantime: nothing left to do.
                let _already_closed = inner.close(id);
            });
        }
        Ok(id)
    }

    async fn close(&self, id: ForwardId) -> KResult<()> {
        self.inner.close(id)
    }

    fn list(&self) -> Vec<ForwardInfo> {
        locked(&self.inner.forwards).clone()
    }
}
