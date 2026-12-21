use moorline_api::agent::AgentService;
use moorline_api::{KError, KResult};
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig, ServeEnd, ServerControl};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The version bridges see in `HelloOk`.
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Reaches the bridge server once it is bound: a rotated token takes effect without a restart.
#[derive(Clone, Default)]
pub struct BridgeControl {
    server: Arc<OnceLock<ServerControl>>,
}

impl BridgeControl {
    /// Bridges must present `token` from now on; those holding the old one are refused.
    pub fn set_token(&self, token: AgentToken) {
        if let Some(server) = self.server.get() {
            server.set_token(token);
        }
    }

    /// Stops serving (the window is closing).
    pub fn shutdown(&self) {
        if let Some(server) = self.server.get() {
            server.shutdown();
        }
    }

    /// Whether this window serves agents.
    pub fn is_serving(&self) -> bool {
        self.server.get().is_some()
    }
}

/// Where this build listens: the user's endpoint, or one of its own for fake builds, so a demo
/// never answers the bridge of a real installation.
pub fn bridge_endpoint() -> KResult<IpcEndpoint> {
    let endpoint = IpcEndpoint::for_current_user()?;
    if cfg!(feature = "fake") {
        let mut name = endpoint.as_os_str().to_owned();
        name.push("-fake");
        return Ok(IpcEndpoint::at(name));
    }
    Ok(endpoint)
}

/// The window's bridge: records `app_path`, binds the endpoint (a headless instance there hands
/// it over first) and serves `agent` until [`BridgeControl::shutdown`]. When another window
/// already serves agents this one runs without the bridge.
pub async fn serve_gui(agent: Arc<dyn AgentService>, config_dir: PathBuf, control: BridgeControl) {
    record_app_path(&config_dir).await;
    let server = match bind(&config_dir, false).await {
        Ok(server) => server,
        Err(KError::Conflict(why)) => {
            tracing::info!(%why, "this window runs without the agent bridge");
            return;
        }
        Err(error) => {
            tracing::warn!(%error, "the agent bridge could not start");
            return;
        }
    };
    // A takeover from a headless instance may take minutes; a token rotated in the meantime is
    // the one bridges present now.
    match AgentToken::load(&config_dir).await {
        Ok(token) => server.control().set_token(token),
        Err(error) => tracing::warn!(%error, "the bridge token could not be read again"),
    }
    if control.server.set(server.control()).is_err() {
        tracing::warn!("the agent bridge was started twice; the second one stops");
        return;
    }
    tracing::info!(endpoint = %server.endpoint(), "serving agents");
    let end = server.serve(agent).await;
    tracing::info!(?end, "the agent bridge stopped");
}

/// `--headless-agent`: serves `agent` until a starting window takes the endpoint over.
/// `Conflict` when a window (or another headless instance) already serves agents.
pub async fn serve_headless(agent: Arc<dyn AgentService>, config_dir: &Path) -> KResult<ServeEnd> {
    let server = bind(config_dir, true).await?;
    tracing::info!(endpoint = %server.endpoint(), "headless: serving agents");
    Ok(server.serve(agent).await)
}

async fn bind(config_dir: &Path, headless: bool) -> KResult<IpcServer> {
    IpcServer::bind(IpcServerConfig {
        endpoint: bridge_endpoint()?,
        token: AgentToken::load_or_create(config_dir).await?,
        app_version: APP_VERSION.to_owned(),
        headless,
    })
    .await
}

/// Writes this binary's path for the bridge, which starts it with `--headless-agent`.
async fn record_app_path(config_dir: &Path) {
    let written = match std::env::current_exe() {
        Ok(exe) => moorline_mcp::write_app_path(config_dir, &exe).await,
        Err(error) => Err(KError::from(error)),
    };
    if let Err(error) = written {
        tracing::warn!(%error, "could not record app_path; the bridge cannot start this app");
    }
}
