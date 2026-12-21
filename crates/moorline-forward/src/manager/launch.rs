use super::inner::Inner;
use super::reporter::StateReporter;
use crate::local::{LocalMode, bind, run_local};
use crate::relay::Tunnel;
use crate::remote::{RemoteListener, request_listener, run_remote};
use crate::session::{RunEnd, SessionPhase};
use crate::spec::{Plan, Target};
use moorline_api::KResult;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::SessionId;
use moorline_api::ssh::{ConnectOptions, SessionLease};
use std::net::SocketAddr;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tracing::info;

/// What listens for a forward.
pub(crate) enum Listener {
    /// `-L` / `-D`: a socket on this machine.
    Local {
        socket: TcpListener,
        mode: LocalMode,
    },
    /// `-R`: the server's listener.
    Remote(RemoteListener),
}

/// A forward between connecting and running.
pub(crate) struct Launched {
    pub(crate) lease: SessionLease,
    pub(crate) phase: watch::Receiver<SessionPhase>,
    pub(crate) listener: Listener,
    pub(crate) bound_port: u16,
}

impl Inner {
    /// Gets the forward a session (a live one to the host is shared) and a listener.
    pub(crate) async fn launch(&self, spec: &ForwardSpec, plan: Plan) -> KResult<Launched> {
        match plan {
            Plan::Local { listen, target } => {
                self.launch_local(spec, listen, LocalMode::Direct(target))
                    .await
            }
            Plan::Dynamic { listen } => self.launch_local(spec, listen, LocalMode::Socks).await,
            Plan::Remote {
                bind_addr,
                bind_port,
                target,
            } => self.launch_remote(spec, bind_addr, bind_port, target).await,
        }
    }

    /// `-L` / `-D`: the port first, so a taken port fails without connecting.
    async fn launch_local(
        &self,
        spec: &ForwardSpec,
        listen: SocketAddr,
        mode: LocalMode,
    ) -> KResult<Launched> {
        let socket: TcpListener = bind(listen).await?;
        let bound_port = socket.local_addr()?.port();
        let lease = self.connect(spec).await?;
        Ok(Launched {
            phase: self.watch_session(lease.id),
            lease,
            listener: Listener::Local { socket, mode },
            bound_port,
        })
    }

    /// `-R`: the server listens on the forward's session.
    async fn launch_remote(
        &self,
        spec: &ForwardSpec,
        bind_addr: String,
        asked_port: u16,
        target: Target,
    ) -> KResult<Launched> {
        let lease = self.connect(spec).await?;
        // Watched before asking, so a reconnect during the request shows as a newer generation.
        let phase = self.watch_session(lease.id);
        let generation = phase.borrow().generation;
        let listener = request_listener(&*self.sessions, lease.id, &bind_addr, asked_port).await?;
        let bound_port = listener.bound_port;
        let remote = RemoteListener {
            listener,
            generation,
            bind_addr,
            asked_port,
            target,
        };
        Ok(Launched {
            phase,
            lease,
            listener: Listener::Remote(remote),
            bound_port,
        })
    }

    async fn connect(&self, spec: &ForwardSpec) -> KResult<SessionLease> {
        let options = ConnectOptions {
            reuse: true,
            timeout: None,
            initiator: spec.created_by.clone(),
        };
        self.sessions.connect(spec.host, options).await
    }

    /// Starts following `session` from the state it is in now.
    fn watch_session(&self, session: SessionId) -> watch::Receiver<SessionPhase> {
        let current = self
            .sessions
            .sessions()
            .into_iter()
            .find(|info| info.id == session)
            .map(|info| info.state);
        self.phases.watch(session, current.as_ref())
    }
}

/// The task behind a forward: serves its listener until stopped or its session ends.
pub(crate) async fn run_forward(
    listener: Listener,
    tunnel: Tunnel,
    reporter: StateReporter,
    stop: oneshot::Receiver<()>,
) {
    let end = match listener {
        Listener::Local { socket, mode } => run_local(socket, mode, tunnel, stop).await,
        Listener::Remote(remote) => run_remote(remote, tunnel, reporter.clone(), stop).await,
    };
    if let RunEnd::SessionEnded(error) = end {
        info!(%error, "forward failed: its session ended");
        reporter.session_ended(error);
    }
}
