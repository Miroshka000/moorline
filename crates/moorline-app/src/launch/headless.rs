use super::{CoreSetup, open_core};
use crate::app_files::{AgentTokenFile, AppDirs};
use crate::bridge::agent_bridge;
use crate::headless::{RefusingApprover, RefusingInteraction};
use std::sync::Arc;
use tokio::runtime::Runtime;

/// `--headless-agent`: started by the bridge when no window runs. No window, no questions:
/// approvals and prompts refuse, unknown host keys are rejected, the vault opens only from the
/// OS keyring. Serves the bridge socket until a starting window takes it over.
pub fn run_headless(dirs: AppDirs, runtime: Runtime) -> anyhow::Result<()> {
    let token = AgentTokenFile::new(&dirs.config_dir);
    token.ensure()?;
    let setup = CoreSetup {
        dirs,
        interaction: Arc::new(RefusingInteraction),
        approver: Arc::new(RefusingApprover),
        headless: true,
    };
    let served = runtime.block_on(async move {
        let core = open_core(setup)?;
        match core.vault.unlock_from_keyring().await {
            Ok(true) => tracing::info!("headless: vault opened from the keyring"),
            Ok(false) => tracing::info!(
                "headless: the vault stays locked; agent calls fail until the window unlocks it"
            ),
            Err(error) => tracing::warn!(%error, "headless: keyring unlock failed"),
        }
        agent_bridge()
            .serve(core.agent.clone(), token.path().to_owned(), true)
            .await
    });
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    served.map_err(anyhow::Error::from)
}
