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
use moorline_api::store::SecretSource;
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

/// The `Core` with the one thing that only the window gets.
pub struct WindowCore {
    pub core: Core,
    /// The vault's saved passwords, for the person at the screen (Keys → the eye). This never
    /// goes into the `Core`: agents and the headless instance get that and nothing else.
    pub secrets: Arc<dyn SecretSource>,
}

/// [`open()`] for the window.
pub async fn open_for_window(config: CoreConfig) -> KResult<WindowCore> {
    open_parts(config, CoreOptions::default()).await
}

/// Opens the vault (unlocked with the key remembered on this device, if there is one), the
/// settings and the TUI profiles, and builds every backend on one event bus. Fails when the vault
/// or `settings.toml` cannot be read; a keyring that does not answer leaves the vault locked.
pub async fn open_with(config: CoreConfig, options: CoreOptions) -> KResult<Core> {
    let opened = open_parts(config, options).await?;
    Ok(opened.core)
}

async fn open_parts(config: CoreConfig, options: CoreOptions) -> KResult<WindowCore> {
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
    let core = Core {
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
    };
    Ok(WindowCore {
        core,
        secrets: stores.secrets,
    })
}

/// `path` resolved against the current folder when it is relative. The agent keeps away from
/// Moorline's folders by their absolute paths and skips relative ones, so every backend gets the
/// same absolute folder.
fn absolute(path: &Path) -> KResult<PathBuf> {
    std::path::absolute(path).map_err(|error| KError::Invalid(format!("folder {path:?}: {error}")))
}

/// What `moorline-ssh` is built from: besides the window ([`WindowCore`]), the only place the
/// vault's secret getters go.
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
    use crate::{KdfParams, MemoryKeyStore, RefusingApprover, RefusingInteraction, SystemAgent};
    use moorline_api::model::IdentityKind;
    use moorline_api::secret::Secret;

    /// A vault in a scratch folder; no OS keyring, a cheap master password, no SSH agent.
    async fn opened_in(folder: &Path) -> WindowCore {
        let config = CoreConfig {
            data_dir: folder.join("data"),
            config_dir: folder.join("config"),
            interaction: Arc::new(RefusingInteraction),
            approver: Arc::new(RefusingApprover),
            headless: true,
        };
        let options = CoreOptions {
            device_keys: Arc::new(MemoryKeyStore::new()),
            kdf: KdfParams {
                memory_kib: 8 * 1024,
                iterations: 1,
                parallelism: 1,
            },
            ssh: SshOptions {
                system_agent: SystemAgent::Off,
                default_keys_dir: None,
                ..SshOptions::default()
            },
        };
        open_parts(config, options).await.unwrap()
    }

    #[tokio::test]
    async fn the_window_reads_a_saved_password_while_the_vault_is_open() {
        let folder = tempfile::tempdir().unwrap();
        let WindowCore { core, secrets } = opened_in(folder.path()).await;
        let master = Secret::new("a master password".to_owned());
        core.vault.initialize(master, false).await.unwrap();
        let password = Some(Secret::new("hunter2".to_owned()));
        let id = core
            .identities
            .add_identity("db".to_owned(), IdentityKind::Password, None, password)
            .await
            .unwrap();
        let read = secrets.secret(id).await.unwrap();
        assert_eq!(read.as_ref().map(Secret::expose), Some("hunter2"));
        core.vault.lock().await.unwrap();
        assert!(
            secrets.secret(id).await.is_err(),
            "a locked vault gives nothing"
        );
    }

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
