//! Binding the endpoint. A starting GUI that finds a headless instance there asks it to hand
//! over and binds once it has let go; a GUI holder is never taken over, and a headless instance
//! never takes over from anyone.

use super::config::IpcServerConfig;
use crate::ipc::{HANDOVER_PATIENCE, IpcEndpoint};
use crate::ipc::client::{ClientIdentity, IpcClient};
use crate::ipc::refusals::hello_retryable;
use crate::ipc::transport::{self, Listener, TransportError};
use moorline_api::{KError, KResult};
use std::io;
use std::time::Duration;
use tokio::time::Instant;

/// How long a GUI waits for a headless holder: longer than its drain of calls in flight.
const TAKEOVER_TIMEOUT: Duration = HANDOVER_PATIENCE;
const REBIND_PAUSE: Duration = Duration::from_millis(50);
const SILENT_HOLDER: &str = "the agent endpoint is held by a process that does not answer";
/// The client name a GUI uses when it asks a headless instance to hand over.
const APP_CLIENT_NAME: &str = "moorline-app";

pub(super) async fn bind_taking_over(config: &IpcServerConfig) -> KResult<Listener> {
    let deadline = Instant::now() + TAKEOVER_TIMEOUT;
    loop {
        match bind_once(&config.endpoint).await {
            Ok(listener) => return Ok(listener),
            Err(TransportError::InUse(_)) if !config.headless => {
                take_over(config, deadline).await?
            }
            Err(e) => return Err(e.into()),
        }
        if Instant::now() >= deadline {
            return Err(KError::Timeout {
                secs: TAKEOVER_TIMEOUT.as_secs(),
            });
        }
        tokio::time::sleep(REBIND_PAUSE).await;
    }
}

async fn bind_once(endpoint: &IpcEndpoint) -> Result<Listener, TransportError> {
    let endpoint = endpoint.clone();
    tokio::task::spawn_blocking(move || Listener::bind(&endpoint))
        .await
        .map_err(|e| TransportError::Io(io::Error::other(e)))?
}

/// Makes the current holder let go of the endpoint; returns when the caller should bind again.
async fn take_over(config: &IpcServerConfig, deadline: Instant) -> KResult<()> {
    let stream = match transport::connect(&config.endpoint).await {
        Ok(stream) => stream,
        Err(e) if e.is_absent() => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let identity = ClientIdentity {
        name: APP_CLIENT_NAME.to_owned(),
        version: config.app_version.clone(),
    };
    let holder = match IpcClient::handshake(stream, &config.token, &identity).await {
        Ok(holder) => holder,
        // A Moorline holder answers `Hello` at once, even while handing over: this one is
        // something else, and waiting out the takeover would not change that.
        Err(KError::Timeout { .. }) => return Err(KError::Conflict(SILENT_HOLDER.to_owned())),
        // The holder is already handing over or just went away: bind again.
        Err(e) if hello_retryable(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    if !holder.app().headless {
        return Err(KError::Conflict(
            "another Moorline window already serves agents".to_owned(),
        ));
    }
    let in_flight = holder.handover().await?;
    tracing::info!(
        in_flight,
        "a headless instance is handing the agent endpoint over"
    );
    tokio::time::timeout_at(deadline, holder.closed())
        .await
        .map_err(|_| KError::Timeout {
            secs: TAKEOVER_TIMEOUT.as_secs(),
        })
}
