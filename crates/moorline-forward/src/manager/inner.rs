use super::launch::{Launched, run_forward};
use super::registry::Registry;
use super::reporter::StateReporter;
use super::running::Running;
use super::table::{Removed, Ticket};
use crate::deps::ForwardDeps;
use crate::relay::Tunnel;
use crate::session::{OnlineHosts, SessionPhases};
use crate::spec::{Plan, effective_expiry};
use chrono::Utc;
use moorline_api::forward::{ForwardSpec, ForwardState};
use moorline_api::ids::ForwardId;
use moorline_api::ssh::SessionManager;
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use std::sync::Arc;
use tokio::sync::oneshot;
use tracing::{Instrument, info, info_span, warn};

/// How a start that fails is handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartMode {
    /// `ForwardManager::open`: all or nothing; a forward that does not start leaves `list()`.
    Open,
    /// A saved forward: one that does not start stays listed as `Failed`.
    Autostart,
}

/// Everything the manager's tasks share.
pub(crate) struct Inner {
    pub(crate) sessions: Arc<dyn SessionManager>,
    pub(crate) hosts: Arc<dyn HostStore>,
    pub(crate) registry: Arc<Registry>,
    pub(crate) phases: SessionPhases,
    pub(crate) online: OnlineHosts,
}

impl Inner {
    pub(crate) fn new(deps: ForwardDeps) -> Self {
        Self {
            sessions: deps.sessions,
            hosts: deps.hosts,
            registry: Arc::new(Registry::new(deps.events)),
            phases: SessionPhases::default(),
            online: OnlineHosts::default(),
        }
    }

    /// Starts forward `id`: checks the spec, lists it as `Starting`, connects (sharing a live
    /// session to the host) and listens. Returns once it is `Listening`.
    pub(crate) async fn start(
        self: &Arc<Self>,
        id: ForwardId,
        mut spec: ForwardSpec,
        mode: StartMode,
    ) -> KResult<ForwardId> {
        let plan = match checked(&mut spec) {
            Ok(plan) => plan,
            Err(error) => {
                // `open` refuses a bad spec before listing anything; a saved one is listed as
                // `Failed`, so the user sees why it did not start.
                if mode == StartMode::Autostart {
                    let ticket = self.registry.insert(id, spec)?;
                    self.start_failed(&ticket, mode, &error).await;
                }
                return Err(error);
            }
        };
        let ticket = self.registry.insert(id, spec.clone())?;
        if let Some(at) = spec.expires_at {
            let expiry = self.schedule_expiry(ticket.clone(), at);
            self.registry.set_expiry(&ticket, expiry);
        }
        let started = match self.launch(&spec, plan).await {
            Ok(launched) => self.run(&ticket, launched).await,
            Err(error) => Err(error),
        };
        match started {
            Ok(()) => {
                info!(forward = %id, host = %spec.host, kind = ?spec.kind, "forward listening");
                Ok(id)
            }
            Err(error) => {
                self.start_failed(&ticket, mode, &error).await;
                Err(error)
            }
        }
    }

    /// Spawns the runner and hands it to the forward; a forward closed while it was starting
    /// has its runner stopped again.
    async fn run(&self, ticket: &Ticket, launched: Launched) -> KResult<()> {
        let Launched {
            lease,
            phase,
            listener,
            bound_port,
        } = launched;
        let traffic = Arc::clone(&ticket.traffic);
        let tunnel = Tunnel::new(Arc::clone(&self.sessions), lease.id, phase, traffic);
        let reporter = StateReporter::new(Arc::clone(&self.registry), ticket.clone());
        let (stop, stop_rx) = oneshot::channel();
        let span = info_span!("forward", id = %ticket.id);
        let task = tokio::spawn(run_forward(listener, tunnel, reporter, stop_rx).instrument(span));
        match self
            .registry
            .attach(ticket, bound_port, Running::new(lease, stop, task))
        {
            Ok(()) => Ok(()),
            Err(running) => {
                running.shutdown().await;
                Err(KError::Cancelled)
            }
        }
    }

    /// An `open` that failed leaves the table; a saved forward stays listed as `Failed`.
    async fn start_failed(&self, ticket: &Ticket, mode: StartMode, error: &KError) {
        match mode {
            StartMode::Open => {
                info!(forward = %ticket.id, %error, "forward did not open");
                if let Some(removed) = self.registry.take_ticket(ticket) {
                    self.teardown(removed).await;
                }
            }
            StartMode::Autostart => {
                warn!(forward = %ticket.id, %error, "saved forward did not start");
                let state = ForwardState::Failed {
                    error: error.to_string(),
                };
                self.registry.update(ticket, state);
            }
        }
    }

    /// Stops what still runs of a removed forward, then announces `Stopped`.
    pub(crate) async fn teardown(&self, removed: Removed) {
        let id = removed.id;
        removed.finish().await;
        self.registry.publish(id, ForwardState::Stopped);
    }
}

/// The plan of `spec`, with the `expires_at` it runs with written back.
fn checked(spec: &mut ForwardSpec) -> KResult<Plan> {
    spec.expires_at = effective_expiry(spec, Utc::now())?;
    Ok(Plan::new(&spec.kind)?)
}
