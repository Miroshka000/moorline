use super::pause::{jittered, sleep_unless_closing};
use super::{BridgeControl, BridgeTurn};
use moorline_api::agent::AgentService;
use moorline_api::{KError, KResult};
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig, ServeEnd};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

/// The version bridges see in `HelloOk`.
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
/// First and longest pause before a window tries to bind the endpoint again.
const BIND_RETRY_FIRST: Duration = Duration::from_secs(2);
const BIND_RETRY_MAX: Duration = Duration::from_secs(60);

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

/// The window's bridge on [`bridge_endpoint`]; see [`serve_gui_at`].
pub async fn serve_gui(agent: Arc<dyn AgentService>, config_dir: PathBuf, control: BridgeControl) {
    match bridge_endpoint() {
        Ok(endpoint) => serve_gui_at(endpoint, agent, config_dir, control).await,
        Err(error) => tracing::warn!(%error, "the agent bridge has no endpoint on this system"),
    }
}

/// The window's bridge: records `app_path`, waits for its turn while another window serves
/// agents, binds `endpoint` (a headless instance there hands it over first) and serves `agent`
/// until [`BridgeControl::shutdown`].
pub async fn serve_gui_at(
    endpoint: IpcEndpoint,
    agent: Arc<dyn AgentService>,
    config_dir: PathBuf,
    control: BridgeControl,
) {
    record_app_path(&config_dir).await;
    let mut closing = control.closing();
    let Some(_turn) = BridgeTurn::wait(&config_dir, closing.clone()).await else {
        return;
    };
    let Some(server) = bind_until_closing(&endpoint, &config_dir, &mut closing).await else {
        return;
    };
    // A takeover from a headless instance may take minutes; a token rotated in the meantime is
    // the one bridges present now.
    match AgentToken::load(&config_dir).await {
        Ok(token) => server.control().set_token(token),
        Err(error) => tracing::warn!(%error, "the bridge token could not be read again"),
    }
    if !control.attach(server.control()) {
        return;
    }
    tracing::info!(endpoint = %server.endpoint(), "serving agents");
    let end = server.serve(agent).await;
    tracing::info!(?end, "the agent bridge stopped");
}

/// Binds as a window, retrying with backoff: the holder may be a window of a build without the
/// turn lock, or a headless instance that did not hand over in time. `None` once closing.
async fn bind_until_closing(
    endpoint: &IpcEndpoint,
    config_dir: &Path,
    closing: &mut watch::Receiver<bool>,
) -> Option<IpcServer> {
    let mut pause = BIND_RETRY_FIRST;
    loop {
        match bind(endpoint, config_dir, false).await {
            Ok(server) => return Some(server),
            Err(KError::Conflict(why)) => {
                tracing::info!(%why, "the agent bridge waits for the endpoint");
            }
            Err(error) => tracing::warn!(%error, "the agent bridge could not start; retrying"),
        }
        if !sleep_unless_closing(jittered(pause), closing).await {
            return None;
        }
        pause = (pause * 2).min(BIND_RETRY_MAX);
    }
}

/// `--headless-agent`: serves `agent` until a starting window takes the endpoint over.
/// `Conflict` when a window (or another headless instance) already serves agents.
pub async fn serve_headless(agent: Arc<dyn AgentService>, config_dir: &Path) -> KResult<ServeEnd> {
    let server = bind(&bridge_endpoint()?, config_dir, true).await?;
    tracing::info!(endpoint = %server.endpoint(), "headless: serving agents");
    Ok(server.serve(agent).await)
}

async fn bind(endpoint: &IpcEndpoint, config_dir: &Path, headless: bool) -> KResult<IpcServer> {
    IpcServer::bind(IpcServerConfig {
        endpoint: endpoint.clone(),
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

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
