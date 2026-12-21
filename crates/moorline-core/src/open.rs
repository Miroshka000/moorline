//! [`open()`] and [`open_with()`]: the `Core` from the real backends.

use crate::headless;
use crate::options::{CoreOptions, SshOptions};
use crate::profiles::load_tui_profiles;
use crate::remote::Remote;
use crate::vault::open_vault;
use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::agent::Approver;
use moorline_api::core::{Core, CoreConfig};
use moorline_api::event::{CoreEvent, EVENT_BUS_CAPACITY};
use moorline_api::interact::Interaction;
use moorline_api::settings::SettingsStore;
use moorline_api::{KError, KResult};
use moorline_config::{OpenSshConfigImporter, SettingsFile};
use moorline_ssh::SshDeps;
use moorline_term::{PtyShells, WeztermTerminals};
use moorline_vault::VaultParts;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::broadcast;

/// The `Core` the app runs on: [`open_with()`] and [`CoreOptions::default`] (the OS keyring,
/// Argon2id of ARCHITECTURE §6, the system SSH agent and the keys in `~/.ssh`).
pub async fn open(config: CoreConfig) -> KResult<Core> {
    open_with(config, CoreOptions::default()).await
}

/// Opens the vault (unlocked with the key remembered on this device, if there is one), the
/// settings and the TUI profiles, and builds every backend on one event bus. Fails when the vault
/// or `settings.toml` cannot be read; a keyring that does not answer leaves the vault locked.
pub async fn open_with(config: CoreConfig, options: CoreOptions) -> KResult<Core> {
    let (config_dir, data_dir) = (absolute(&config.config_dir)?, absolute(&config.data_dir)?);
    let (interaction, approver) =
        headless::callbacks(config.headless, config.interaction, config.approver);
    let (events, _) = broadcast::channel(EVENT_BUS_CAPACITY);
    let stores = open_vault(&data_dir, options.kdf, options.device_keys, &events).await?;
    let settings: Arc<dyn SettingsStore> =
        Arc::new(SettingsFile::open(&config_dir, events.clone()).await?);
    let tui_profiles = load_tui_profiles(&config_dir).await?;
    let ssh = ssh_deps(&stores, interaction, options.ssh, &events);
    let remote = Remote::wire(ssh, Arc::clone(&settings))?;
    let agent = agent_service(&stores, &remote, approver, &events, config_dir, data_dir);
    let vault = stores.vault.status();
    tracing::info!(headless = config.headless, ?vault, "core opened");
    Ok(Core {
        vault: stores.vault,
        hosts: stores.hosts,
        identities: stores.identities,
        known_hosts: stores.known_hosts,
        audit: stores.audit,
        ssh_config: Arc::new(OpenSshConfigImporter::new()),
        settings,
        sessions: remote.sessions,
        fs: remote.fs,
        transfers: remote.transfers,
        forwards: remote.forwards,
        terminals: Arc::new(WeztermTerminals::new()),
        tui_profiles: Arc::new(tui_profiles),
        local_shells: Arc::new(PtyShells::new()),
        agent: Arc::new(agent),
        events,
    })
}

/// `path` resolved against the current folder when it is relative. The agent keeps away from
/// Moorline's folders by their absolute paths and skips relative ones, so every backend gets the
/// same absolute folder.
fn absolute(path: &Path) -> KResult<PathBuf> {
    std::path::absolute(path).map_err(|error| KError::Invalid(format!("folder {path:?}: {error}")))
}

/// What `moorline-ssh` is built from: the only place the vault's secret getters go.
fn ssh_deps(
    stores: &VaultParts,
    interaction: Arc<dyn Interaction>,
    options: SshOptions,
    events: &broadcast::Sender<CoreEvent>,
) -> SshDeps {
    SshDeps {
        hosts: Arc::clone(&stores.hosts),
        identities: Arc::clone(&stores.identities),
        secrets: Arc::clone(&stores.secrets),
        known_hosts: Arc::clone(&stores.known_hosts),
        interaction,
        events: events.clone(),
        options,
    }
}

/// The agent tools on the same stores and remote services the UI uses. `config_dir` and
/// `data_dir` are Moorline's own folders, which agents may never touch.
fn agent_service(
    stores: &VaultParts,
    remote: &Remote,
    approver: Arc<dyn Approver>,
    events: &broadcast::Sender<CoreEvent>,
    config_dir: PathBuf,
    data_dir: PathBuf,
) -> AgentServiceImpl {
    AgentServiceImpl::new(AgentDeps {
        hosts: Arc::clone(&stores.hosts),
        sessions: Arc::clone(&remote.sessions),
        fs: Arc::clone(&remote.fs),
        transfers: Arc::clone(&remote.transfers),
        forwards: Arc::clone(&remote.forwards),
        audit: Arc::clone(&stores.audit),
        approver,
        events: events.clone(),
        config_dir,
        data_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_reach_the_backends_absolute() {
        let relative = absolute(Path::new("moorline-data")).unwrap();
        assert!(relative.is_absolute(), "{relative:?}");
        assert!(relative.ends_with("moorline-data"));
        let here = std::env::current_dir().unwrap();
        assert_eq!(absolute(&here).unwrap(), here);
        assert!(matches!(absolute(Path::new("")), Err(KError::Invalid(_))));
    }
}
