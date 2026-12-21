use super::open_core;
use crate::app_files::AppDirs;
use crate::bridge::serve_headless;
use moorline_api::core::CoreConfig;
use moorline_api::store::{Vault, VaultStatus};
use moorline_core::{RefusingApprover, RefusingInteraction};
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
        log_vault_state(core.vault.as_ref());
        serve_headless(core.agent.clone(), &dirs.config_dir).await
    });
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    match served? {
        ServeEnd::HandedOver => tracing::info!("headless: a window took the bridge over"),
        ServeEnd::ShutDown => tracing::info!("headless: stopped"),
    }
    Ok(())
}

/// Says whether agent calls can work. Opening the core already tried the OS keyring; a second
/// read would ask the user again (macOS Keychain) and repeat the first failure in the log.
fn log_vault_state(vault: &dyn Vault) {
    if vault.status() == VaultStatus::Unlocked {
        tracing::info!("headless: vault opened from the keyring");
    } else {
        tracing::info!(
            "headless: the vault stays locked; agent calls fail until the window unlocks it"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::secret::Secret;
    use moorline_testkit::{FAKE_MASTER_PASSWORD, FakeCore, VaultStart};

    #[tokio::test]
    async fn the_headless_host_does_not_read_the_keyring_again() {
        let fake = FakeCore::builder().vault(VaultStart::Locked).build();
        let vault = fake.core.vault.clone();
        let master = || Secret::new(FAKE_MASTER_PASSWORD.to_owned());
        vault.unlock(master(), true).await.expect("remembered");
        vault.lock().await.expect("locked again");
        log_vault_state(vault.as_ref());
        assert_eq!(vault.status(), VaultStatus::Locked);
    }
}
