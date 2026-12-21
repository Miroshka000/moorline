use super::backoff::Backoff;
use super::request::cancel_listener;
use super::target::connect_target;
use crate::manager::StateReporter;
use crate::relay::{MAX_CONNECTIONS_PER_FORWARD, Tunnel, log_panic};
use crate::session::{Link, RunEnd};
use crate::spec::Target;
use moorline_api::forward::ForwardState;
use moorline_api::ssh::{IncomingForward, RemoteForwardListener};
use tokio::sync::oneshot;
use tokio::task::JoinSet;
use tracing::warn;

/// A `-R` listener the server granted, with what it takes to ask for it again.
pub(crate) struct RemoteListener {
    pub(crate) listener: RemoteForwardListener,
    /// The session generation it was requested on.
    pub(crate) generation: u64,
    pub(crate) bind_addr: String,
    /// The port the spec asked for (0: any).
    pub(crate) asked_port: u16,
    pub(crate) target: Target,
}

/// Why serving a listener ended.
enum Served {
    Stop,
    Ended(String),
    /// The server listener is gone (the connection dropped); ask for it again.
    Lost,
}

/// One `-R` forward at work; asking the server again is in `reestablish.rs`.
pub(super) struct Runner {
    pub(super) bind_addr: String,
    pub(super) asked_port: u16,
    /// Where the server listens (or listened before the connection dropped).
    pub(super) bound_port: u16,
    /// The session generation the server listener belongs to.
    pub(super) generation: u64,
    pub(super) target: Target,
    pub(super) tunnel: Tunnel,
    pub(super) reporter: StateReporter,
    pub(super) connections: JoinSet<()>,
    pub(super) backoff: Backoff,
}

/// Serves a `-R` forward until `stop` (then the server stops listening) or the session ends.
/// When a reconnect takes the server listener away, it is requested again.
pub(crate) async fn run_remote(
    remote: RemoteListener,
    tunnel: Tunnel,
    reporter: StateReporter,
    mut stop: oneshot::Receiver<()>,
) -> RunEnd {
    let RemoteListener {
        mut listener,
        generation,
        bind_addr,
        asked_port,
        target,
    } = remote;
    let mut runner = Runner {
        bind_addr,
        asked_port,
        bound_port: listener.bound_port,
        generation,
        target,
        tunnel,
        reporter,
        connections: JoinSet::new(),
        backoff: Backoff::new(),
    };
    loop {
        match runner.serve(&mut listener, &mut stop).await {
            Served::Stop => {
                // Connections are cut first: the server may be slow to answer the cancel.
                runner.connections.shutdown().await;
                runner.cancel().await;
                return RunEnd::Stopped;
            }
            Served::Ended(reason) => return RunEnd::SessionEnded(reason),
            Served::Lost => runner.reporter.set(ForwardState::Starting),
        }
        match runner.reestablish(&mut stop).await {
            Ok(again) => listener = again,
            Err(end) => return end,
        }
    }
}

impl Runner {
    async fn serve(
        &mut self,
        listener: &mut RemoteForwardListener,
        stop: &mut oneshot::Receiver<()>,
    ) -> Served {
        loop {
            tokio::select! {
                _ = &mut *stop => return Served::Stop,
                incoming = listener.incoming.recv() => match incoming {
                    Some(incoming) => self.admit(incoming),
                    None => return Served::Lost,
                },
                changed = self.tunnel.phase_mut().changed() => {
                    if changed.is_err() {
                        return Served::Stop;
                    }
                    if let Some(served) = self.after_phase_change() {
                        return served;
                    }
                }
                Some(finished) = self.connections.join_next() => log_panic(finished),
            }
        }
    }

    /// The server listener dies with its connection: when the session drops or comes back
    /// on a new connection, the listener is lost.
    fn after_phase_change(&mut self) -> Option<Served> {
        let phase = self.tunnel.phase_mut().borrow_and_update().clone();
        match phase.link {
            Link::Ended(reason) => Some(Served::Ended(reason)),
            Link::Down => Some(Served::Lost),
            Link::Up if phase.generation != self.generation => Some(Served::Lost),
            Link::Up => None,
        }
    }

    fn admit(&mut self, incoming: IncomingForward) {
        if self.connections.len() >= MAX_CONNECTIONS_PER_FORWARD {
            // Dropping the channel closes it.
            warn!(
                "a forward already carries {MAX_CONNECTIONS_PER_FORWARD} connections; closing a new one"
            );
            return;
        }
        let task = connect_target(incoming, self.target.clone(), self.tunnel.clone());
        self.connections.spawn(task);
    }

    async fn cancel(&self) {
        let (sessions, session) = (self.tunnel.sessions(), self.tunnel.session());
        cancel_listener(sessions, session, &self.bind_addr, self.bound_port).await;
    }
}
