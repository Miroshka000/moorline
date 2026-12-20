//! [`IpcServer`]: the app's end of the bridge protocol around its `AgentService`.

use super::config::{IpcServerConfig, ServerLimits};
use super::connection::serve_connection;
use super::control::ServerControl;
use super::in_flight::InFlight;
use super::shared::{Phase, Shared, reached};
use super::takeover::bind_taking_over;
use crate::ipc::IpcEndpoint;
use crate::ipc::transport::{Listener, ServerStream, TransportError};
use moorline_api::KResult;
use moorline_api::agent::AgentService;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;

/// Pause after a failed accept, so a broken endpoint does not spin.
const ACCEPT_RETRY: Duration = Duration::from_millis(100);

/// Why [`IpcServer::serve`] returned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServeEnd {
    /// A starting GUI took over: the calls in flight finished, the endpoint is released. A
    /// headless instance exits now.
    HandedOver,
    /// [`ServerControl::shutdown`] was called.
    ShutDown,
}

/// The app's end of the protocol: authenticates bridges, routes their calls through
/// `moorline_api::agent::dispatch`, runs them concurrently, cancels them on `Cancel` or when the
/// bridge leaves, serves the tool catalog and hands the endpoint over to a starting GUI.
pub struct IpcServer {
    listener: Listener,
    endpoint: IpcEndpoint,
    app_version: String,
    headless: bool,
    control: ServerControl,
    limits: ServerLimits,
}

impl IpcServer {
    /// Binds the endpoint. A GUI (`headless: false`) that finds a headless instance there makes it
    /// hand over first (up to 150 s); another window holding it is `Conflict`. A headless
    /// instance finding the endpoint taken gets `Conflict` and should exit.
    pub async fn bind(config: IpcServerConfig) -> KResult<Self> {
        let listener = bind_taking_over(&config).await?;
        Ok(Self {
            listener,
            control: ServerControl::new(config.token),
            endpoint: config.endpoint,
            app_version: config.app_version,
            headless: config.headless,
            limits: ServerLimits::default(),
        })
    }

    /// Rotates the token or stops the server while it runs.
    pub fn control(&self) -> ServerControl {
        self.control.clone()
    }

    /// Where this server listens.
    pub fn endpoint(&self) -> &IpcEndpoint {
        &self.endpoint
    }

    /// Serves bridges until a GUI takes over or [`ServerControl::shutdown`]. Spawn it on the
    /// app's runtime.
    pub async fn serve(self, agent: Arc<dyn AgentService>) -> ServeEnd {
        let Self {
            mut listener,
            endpoint: _,
            app_version,
            headless,
            control,
            limits,
        } = self;
        let shared = Arc::new(Shared {
            agent,
            app_version,
            headless,
            limits,
            token: control.token.subscribe(),
            phase: watch::channel(Phase::Serving).0,
            in_flight: Arc::new(InFlight::default()),
        });
        let mut connections = JoinSet::new();
        let end = accept_until_end(&mut listener, &shared, &mut connections, &control).await;
        if end == ServeEnd::HandedOver {
            drain(&shared, &control).await;
        }
        drop(listener);
        shared.advance(Phase::Closing);
        while let Some(finished) = connections.join_next().await {
            report(finished);
        }
        end
    }

    #[cfg(test)]
    pub(crate) fn with_limits(mut self, limits: ServerLimits) -> Self {
        self.limits = limits;
        self
    }
}

async fn accept_until_end(
    listener: &mut Listener,
    shared: &Arc<Shared>,
    connections: &mut JoinSet<()>,
    control: &ServerControl,
) -> ServeEnd {
    let permits = Arc::new(Semaphore::new(shared.limits.connections));
    let mut phase = shared.phase.subscribe();
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                if admit(accepted, &permits, shared, connections).is_err() {
                    tokio::time::sleep(ACCEPT_RETRY).await;
                }
            }
            () = reached(&mut phase, Phase::HandingOver) => return ServeEnd::HandedOver,
            () = control.shutdown.cancelled() => return ServeEnd::ShutDown,
            Some(finished) = connections.join_next(), if !connections.is_empty() => report(finished),
        }
    }
}

fn admit(
    accepted: Result<ServerStream, TransportError>,
    permits: &Arc<Semaphore>,
    shared: &Arc<Shared>,
    connections: &mut JoinSet<()>,
) -> Result<(), TransportError> {
    let stream = match accepted {
        Ok(stream) => stream,
        Err(TransportError::ForeignOwner(_)) => {
            tracing::warn!("refused a connection from another user");
            return Ok(());
        }
        Err(e) => {
            tracing::warn!(error = %e, "could not accept a bridge connection");
            return Err(e);
        }
    };
    let Ok(permit) = Arc::clone(permits).try_acquire_owned() else {
        tracing::warn!("refused a bridge connection: too many connections");
        return Ok(());
    };
    let shared = Arc::clone(shared);
    connections.spawn(async move {
        serve_connection(stream, shared).await;
        drop(permit);
    });
    Ok(())
}

/// After a handover: let the calls in flight finish, within a bound (a shutdown cuts it short).
async fn drain(shared: &Shared, control: &ServerControl) {
    let drained = tokio::time::timeout(shared.limits.handover_drain, shared.in_flight.wait_idle());
    tokio::select! {
        drained = drained => {
            if drained.is_err() {
                tracing::warn!(
                    in_flight = shared.in_flight.current(),
                    "calls still running after the handover wait are cancelled"
                );
            }
        }
        () = control.shutdown.cancelled() => {
            tracing::debug!("shut down while handing over: running calls are cancelled");
        }
    }
}

fn report(finished: Result<(), tokio::task::JoinError>) {
    if let Err(e) = finished {
        tracing::error!(error = %e, "a bridge connection task failed");
    }
}
