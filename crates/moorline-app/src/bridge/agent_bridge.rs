use async_trait::async_trait;
use moorline_api::agent::AgentService;
use moorline_api::{KError, KResult};
use std::path::PathBuf;
use std::sync::Arc;

/// What a starting GUI found on the bridge socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoverOutcome {
    /// Nobody serves the socket: the GUI binds it.
    Free,
    /// A headless instance accepted the handover; it releases the socket after `in_flight` calls.
    Accepted { in_flight: u32 },
    /// Another GUI serves it: this one runs without the bridge.
    TakenByGui,
}

/// How the app reaches the agent bridge protocol (`moorline_api::ipc`), implemented by the
/// `moorline-mcp` library (P7: `IpcServer`, `IpcClient`).
#[async_trait]
pub trait AgentBridge: Send + Sync {
    /// Serves the bridge socket with `agent` until the process ends or, in headless mode, a GUI
    /// takes the socket over.
    async fn serve(
        &self,
        agent: Arc<dyn AgentService>,
        token_file: PathBuf,
        headless: bool,
    ) -> KResult<()>;
    /// Sent by a starting GUI: asks a headless instance on the socket to hand it over.
    async fn request_handover(&self, token_file: PathBuf) -> KResult<HandoverOutcome>;
}

/// The bridge before round 2 wires `moorline-mcp` in: every call says so, the app runs without
/// agents. Kept behind [`AgentBridge`] so the wiring is one constructor.
pub struct UnwiredBridge;

const UNWIRED: &str = "the agent bridge (moorline-mcp) is wired into the app in round 2";

#[async_trait]
impl AgentBridge for UnwiredBridge {
    async fn serve(
        &self,
        _agent: Arc<dyn AgentService>,
        _token_file: PathBuf,
        _headless: bool,
    ) -> KResult<()> {
        Err(KError::Unsupported(UNWIRED.to_owned()))
    }

    async fn request_handover(&self, _token_file: PathBuf) -> KResult<HandoverOutcome> {
        Err(KError::Unsupported(UNWIRED.to_owned()))
    }
}

/// The bridge this build uses.
pub fn agent_bridge() -> Arc<dyn AgentBridge> {
    Arc::new(UnwiredBridge)
}
