use super::Touch;
use moorline_api::ids::{HostId, SessionId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The shared log, and which host each session belongs to.
#[derive(Clone, Default)]
pub struct Log {
    touches: Arc<Mutex<Vec<Touch>>>,
    sessions: Arc<Mutex<HashMap<SessionId, HostId>>>,
}

impl Log {
    pub(super) fn push(&self, touch: Touch) {
        lock(&self.touches).push(touch);
    }

    /// The host `session` was opened to.
    pub(super) fn host(&self, session: SessionId) -> Option<HostId> {
        lock(&self.sessions).get(&session).copied()
    }

    pub(super) fn opened(&self, session: SessionId, host: HostId) {
        lock(&self.sessions).insert(session, host);
    }

    pub fn count(&self) -> usize {
        lock(&self.touches).len()
    }

    /// Everything logged after the first `start` entries.
    pub fn since(&self, start: usize) -> Vec<Touch> {
        lock(&self.touches)
            .get(start..)
            .unwrap_or_default()
            .to_vec()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
