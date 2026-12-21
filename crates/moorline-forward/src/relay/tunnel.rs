use super::metered::Metered;
use super::{Direction, Traffic};
use crate::session::{Link, SessionPhase};
use moorline_api::ids::SessionId;
use moorline_api::ssh::{ChannelIo, SessionManager};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, copy_bidirectional_with_sizes};
use tokio::sync::watch;
use tokio::time::timeout;
use tracing::debug;

/// How long a new connection waits for its channel: for a reconnecting session to come back,
/// then for the server to open the `direct-tcpip` channel.
pub(crate) const CHANNEL_OPEN_TIMEOUT: Duration = Duration::from_secs(30);
/// Copy buffer per direction; an SSH channel packet carries at most 32 KiB.
const RELAY_BUFFER_BYTES: usize = 32 * 1024;

/// What the connections of one forward go through: its session and its counters.
#[derive(Clone)]
pub(crate) struct Tunnel {
    sessions: Arc<dyn SessionManager>,
    session: SessionId,
    phase: watch::Receiver<SessionPhase>,
    traffic: Arc<Traffic>,
}

impl Tunnel {
    pub(crate) fn new(
        sessions: Arc<dyn SessionManager>,
        session: SessionId,
        phase: watch::Receiver<SessionPhase>,
        traffic: Arc<Traffic>,
    ) -> Self {
        Self {
            sessions,
            session,
            phase,
            traffic,
        }
    }

    pub(crate) fn sessions(&self) -> &dyn SessionManager {
        &*self.sessions
    }

    pub(crate) fn session(&self) -> SessionId {
        self.session
    }

    /// The forward's view of its session.
    pub(crate) fn phase(&self) -> &watch::Receiver<SessionPhase> {
        &self.phase
    }

    /// The same, for runners that wait on changes.
    pub(crate) fn phase_mut(&mut self) -> &mut watch::Receiver<SessionPhase> {
        &mut self.phase
    }

    /// A `direct-tcpip` channel to `host:port` as the server resolves it. A connection that
    /// arrives while the session reconnects waits for it instead of failing at once.
    pub(crate) async fn open_channel(&self, host: &str, port: u16) -> KResult<ChannelIo> {
        let secs = CHANNEL_OPEN_TIMEOUT.as_secs();
        let mut phase = self.phase.clone();
        let link = timeout(
            CHANNEL_OPEN_TIMEOUT,
            phase.wait_for(|phase| phase.link != Link::Down),
        )
        .await
        .map_err(|_| KError::Timeout { secs })?
        .map(|phase| phase.link.clone())
        .map_err(|_| KError::Disconnected)?;
        if link != Link::Up {
            return Err(KError::Disconnected);
        }
        let open = self
            .sessions
            .open_direct_tcpip(self.session, host.to_owned(), port);
        timeout(CHANNEL_OPEN_TIMEOUT, open)
            .await
            .map_err(|_| KError::Timeout { secs })?
    }

    /// Pipes `local` and `remote` both ways until both sides are done, counting bytes and the
    /// connection. `local` is the TCP side on this machine, `remote` the channel to the server.
    pub(crate) async fn relay<L, R>(&self, local: L, remote: R)
    where
        L: AsyncRead + AsyncWrite + Unpin,
        R: AsyncRead + AsyncWrite + Unpin,
    {
        let _open = self.traffic.open_connection();
        let mut local = Metered::new(local, Arc::clone(&self.traffic), Direction::Out);
        let mut remote = Metered::new(remote, Arc::clone(&self.traffic), Direction::In);
        let copied = copy_bidirectional_with_sizes(
            &mut local,
            &mut remote,
            RELAY_BUFFER_BYTES,
            RELAY_BUFFER_BYTES,
        )
        .await;
        if let Err(error) = copied {
            debug!(%error, "forwarded connection ended with an error");
        }
    }
}
