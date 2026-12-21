//! `connect`: reuse a live session or start a new one, and put a fresh connection to work.

use super::entry::SessionEntry;
use super::inner::Inner;
use super::supervisor::supervise;
use crate::connect::{ConnectClock, Establish, Established, establish};
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::model::Host;
use moorline_api::ssh::{ConnectOptions, SessionLease};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;

/// Ends a session whose connect was abandoned (the caller dropped the future).
struct EndUnlessDone {
    inner: Arc<Inner>,
    session: SessionId,
    done: bool,
}

impl Drop for EndUnlessDone {
    fn drop(&mut self) {
        if !self.done {
            self.inner
                .end(self.session, Some("the connect was cancelled".to_owned()));
        }
    }
}

impl Inner {
    pub(crate) async fn connect(
        self: &Arc<Self>,
        host_id: HostId,
        opts: ConnectOptions,
    ) -> KResult<SessionLease> {
        let host = self.deps.hosts.host(host_id).await?;
        if opts.reuse
            && let Some(entry) = self.reusable(host_id)
        {
            return Ok(entry.lease());
        }
        let entry = SessionEntry::new(
            SessionId::new(),
            host_id,
            opts.initiator.clone(),
            opts.reuse,
        );
        let lease = entry.lease();
        self.insert(Arc::clone(&entry));
        let mut guard = EndUnlessDone {
            inner: Arc::clone(self),
            session: entry.id,
            done: false,
        };
        let via_jump = host.jump_hosts.first().copied();
        self.publish_state(&entry, SessionState::Connecting { via_jump });
        let budget = opts.timeout.unwrap_or(self.deps.options.connect_timeout);
        let mut stopped = entry.stopped();
        // `disconnect` during the connect drops it at once, questions to the user included.
        let result = tokio::select! {
            result = self.establish_for(&entry, &host, budget, Step::Connect) => result,
            _ = stopped.wait_for(|stopped| *stopped) => Err(KError::Disconnected),
        };
        guard.done = true;
        let established = match result {
            Ok(established) => established,
            Err(error) => {
                self.end(entry.id, Some(error.to_string()));
                return Err(error);
            }
        };
        // `None`: `disconnect` came first; the session is already gone.
        let ended = self
            .go_live(&entry, established)
            .await
            .ok_or(KError::Disconnected)?;
        tokio::spawn(supervise(Arc::clone(self), entry, ended));
        Ok(lease)
    }

    /// Connects `host` for `entry` within `budget` of network time.
    pub(crate) async fn establish_for(
        &self,
        entry: &SessionEntry,
        host: &Host,
        budget: Duration,
        step: Step,
    ) -> KResult<Established> {
        let clock = ConnectClock::default();
        let on_authenticating = || {
            // A reconnect goes `Reconnecting` → `Connected` and shows no steps in between.
            if step == Step::Connect {
                self.publish_state(entry, SessionState::Authenticating);
            }
        };
        let cx = Establish {
            deps: &self.deps,
            grants: &self.grants,
            target: host,
            initiator: entry.initiator.clone(),
            clock: clock.clone(),
            on_authenticating: &on_authenticating,
        };
        clock.limit(budget, establish(&cx)).await
    }

    /// Makes `established` the session's connection and announces `Connected`; returns the
    /// signal of the connection's end. `None` when the session stopped meanwhile: the
    /// connection is closed instead.
    pub(crate) async fn go_live(
        &self,
        entry: &SessionEntry,
        established: Established,
    ) -> Option<oneshot::Receiver<String>> {
        if let Err(unwanted) = entry.install(Arc::new(established.connection)) {
            unwanted.close().await;
            return None;
        }
        self.publish_state(entry, SessionState::Connected);
        Some(established.ended)
    }
}

/// Whether a connect is the first one of its session or a reconnect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Connect,
    Reconnect,
}
