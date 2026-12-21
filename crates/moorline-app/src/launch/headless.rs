use super::open_core;
use crate::app_files::AppDirs;
use crate::bridge::serve_headless;
use crate::headless::{RefusingApprover, RefusingInteraction};
use moorline_api::core::CoreConfig;
use moorline_mcp::ipc::ServeEnd;
use std::sync::Arc;
use tokio::runtime::Runtime;

/// `--headless-agent`: started by the bridge when no window runs. No window, no questions:
/// approvals and prompts refuse, unknown host keys are rejected, the vault opens only from the
/// OS keyring. Serves the bridge socket until a starting window takes it over.
pub fn run_headless(dirs: AppDirs, runtime: Runtime) -> anyhow::Result<()> {
    let config = CoreConfig {
        data_dir: dirs.data_dir,
        config_dir: dirs.config_dir.clone(),
        interaction: Arc::new(RefusingInteraction),
        approver: Arc::new(RefusingApprover),
        headless: true,
    };
    let served = runtime.block_on(async move {
        let core = open_core(config).await?;
        match core.vault.unlock_from_keyring().await {
            Ok(true) => tracing::info!("headless: vault opened from the keyring"),
            Ok(false) => tracing::info!(
                "headless: the vault stays locked; agent calls fail until the window unlocks it"
            ),
            Err(error) => tracing::warn!(%error, "headless: keyring unlock failed"),
        }
        serve_headless(core.agent.clone(), &dirs.config_dir).await
    });
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    match served? {
        ServeEnd::HandedOver => tracing::info!("headless: a window took the bridge over"),
        ServeEnd::ShutDown => tracing::info!("headless: stopped"),
    }
    Ok(())
}
