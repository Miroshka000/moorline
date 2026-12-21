//! [`AppLink`]: the bridge's connection to the app, made on first use and remade when the app
//! goes away (it restarted, or a GUI took over from a headless instance).

use super::config::BridgeConfig;
use super::launcher::Launcher;
use crate::AgentToken;
use crate::ipc::refusals::{hello_retryable, is_handing_over};
use crate::ipc::transport::{self, ClientStream};
use crate::ipc::{CatalogEntry, ClientIdentity, HANDOVER_PATIENCE, IpcClient};
use moorline_api::{KError, KResult};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

const POLL_INTERVAL: Duration = Duration::from_millis(100);
/// An app that just closed our connection is probably coming back (a GUI taking over).
const RECONNECT_GRACE: Duration = Duration::from_secs(5);
const HEADLESS_START_TIMEOUT: Duration = Duration::from_secs(15);
/// How long one connect may keep retrying an app that is handing over: the old app may finish
/// its calls in flight for up to [`HANDOVER_DRAIN`](crate::ipc::HANDOVER_DRAIN) first.
const CONNECT_PATIENCE: Duration = HANDOVER_PATIENCE;
const STILL_SWITCHING: &str = "Moorline is still switching to the app window; call again later";
/// A Moorline app answers `Hello` at once, even while handing over.
const NOT_ANSWERING: &str = "the agent endpoint does not answer: ask the user to restart Moorline";
const BRIDGE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Whether reaching the app may start one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Launch {
    Allowed,
    Never,
}

pub(super) struct AppLink {
    config: BridgeConfig,
    launcher: Launcher,
    connection: Mutex<Connection>,
}

/// How a tool call ended, and whether a headless app answered it.
pub(super) struct Answer {
    pub(super) outcome: KResult<Value>,
    /// A headless app refuses every question: a denial from it was nobody's choice.
    pub(super) headless: bool,
}

impl Answer {
    /// No app answered: it could not be reached, or the call was given up.
    pub(super) fn unanswered(error: KError) -> Self {
        Self {
            outcome: Err(error),
            headless: false,
        }
    }

    fn from_app(app: &IpcClient, outcome: KResult<Value>) -> Self {
        Self {
            outcome,
            headless: app.app().headless,
        }
    }
}

#[derive(Default)]
struct Connection {
    current: Option<IpcClient>,
    /// An app answered before: when it is gone, wait for it (or its successor) before
    /// starting another one.
    ever_connected: bool,
}

impl AppLink {
    pub(super) fn new(config: BridgeConfig) -> Self {
        Self {
            launcher: Launcher::new(config.config_dir.clone()),
            config,
            connection: Mutex::default(),
        }
    }

    /// Calls `tool` in the app, starting a headless app if none runs. A call the app refused
    /// because it was handing over to a GUI did not run; it goes once more to the new app.
    pub(super) async fn call(&self, client: &str, tool: &str, params: Value) -> Answer {
        let first = match self.connection(client, Launch::Allowed).await {
            Ok(app) => app,
            Err(error) => return Answer::unanswered(error),
        };
        let outcome = first.call(tool, params.clone()).await;
        if !matches!(&outcome, Err(e) if is_handing_over(e)) {
            return Answer::from_app(&first, outcome);
        }
        self.retire(&first).await;
        match self.connection(client, Launch::Allowed).await {
            Ok(successor) => {
                let outcome = successor.call(tool, params).await;
                Answer::from_app(&successor, outcome)
            }
            Err(error) => Answer::unanswered(error),
        }
    }

    /// The running app's tool catalog. Listing tools never starts an app.
    pub(super) async fn catalog(&self, client: &str) -> KResult<Vec<CatalogEntry>> {
        self.connection(client, Launch::Never)
            .await?
            .list_tools()
            .await
    }

    async fn connection(&self, client: &str, launch: Launch) -> KResult<IpcClient> {
        let mut connection = self.connection.lock().await;
        if let Some(live) = connection.current.as_ref().filter(|c| !c.is_closed()) {
            return Ok(live.clone());
        }
        connection.current = None;
        let fresh = self
            .connect(client, connection.ever_connected, launch)
            .await?;
        connection.current = Some(fresh.clone());
        connection.ever_connected = true;
        Ok(fresh)
    }

    /// Drops `old` so the next call connects anew.
    async fn retire(&self, old: &IpcClient) {
        let mut connection = self.connection.lock().await;
        if connection
            .current
            .as_ref()
            .is_some_and(|c| c.same_connection(old))
        {
            connection.current = None;
        }
    }

    /// Connects and says `Hello`. An app that is handing over (it refuses `Hello`, or drops the
    /// connection unanswered when it lets go) is retried until its successor answers; nothing
    /// was sent yet, so retrying is always safe.
    async fn connect(
        &self,
        client: &str,
        mut reconnecting: bool,
        launch: Launch,
    ) -> KResult<IpcClient> {
        let deadline = Instant::now() + CONNECT_PATIENCE;
        let identity = ClientIdentity {
            name: client.to_owned(),
            version: BRIDGE_VERSION.to_owned(),
        };
        loop {
            let stream = self.reach(reconnecting, launch).await?;
            let token = AgentToken::load(&self.config.config_dir).await?;
            match IpcClient::handshake(stream, &token, &identity).await {
                Err(e) if hello_retryable(&e) && Instant::now() < deadline => {
                    reconnecting = true;
                    tokio::time::sleep(POLL_INTERVAL).await;
                }
                Err(e) if hello_retryable(&e) => {
                    tracing::warn!(error = %e, "the app kept refusing Hello");
                    return Err(KError::Connection(STILL_SWITCHING.to_owned()));
                }
                Err(KError::Timeout { .. }) => {
                    return Err(KError::Connection(NOT_ANSWERING.to_owned()));
                }
                other => return other,
            }
        }
    }

    /// A connected stream to the app: now, after a grace period when the app just left, or
    /// after starting a headless app.
    async fn reach(&self, reconnecting: bool, launch: Launch) -> KResult<ClientStream> {
        if let Some(stream) = self.try_connect().await? {
            return Ok(stream);
        }
        if reconnecting && let Some(stream) = self.wait_for_app(RECONNECT_GRACE).await? {
            return Ok(stream);
        }
        if launch == Launch::Never || !self.config.launch_app {
            return Err(KError::Connection(
                "Moorline is not running: open the Moorline app".to_owned(),
            ));
        }
        self.launcher.launch().await?;
        self.wait_for_app(HEADLESS_START_TIMEOUT)
            .await?
            .ok_or_else(|| KError::Connection("Moorline did not start within 15 s".to_owned()))
    }

    async fn wait_for_app(&self, patience: Duration) -> KResult<Option<ClientStream>> {
        let deadline = Instant::now() + patience;
        while Instant::now() < deadline {
            tokio::time::sleep(POLL_INTERVAL).await;
            if let Some(stream) = self.try_connect().await? {
                return Ok(Some(stream));
            }
        }
        Ok(None)
    }

    /// `None` while nobody serves the endpoint.
    async fn try_connect(&self) -> KResult<Option<ClientStream>> {
        match transport::connect(&self.config.endpoint).await {
            Ok(stream) => Ok(Some(stream)),
            Err(e) if e.is_absent() => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests;
