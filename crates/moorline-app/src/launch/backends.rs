//! The real backends behind the [`Core`], wired here until I1's `moorline_core::open` is merged
//! (round 2 runs I1 and I2 side by side). This is the only file of the app that names a backend
//! type; at the merge it becomes a call to `moorline_core::open` (docs/interface-requests/I2.md).

use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::core::{Core, CoreConfig};
use moorline_api::event::{CoreEvent, EVENT_BUS_CAPACITY};
use moorline_api::forward::ForwardManager;
use moorline_api::interact::Interaction;
use moorline_api::paths::PROFILES_DIR_NAME;
use moorline_api::settings::SettingsStore;
use moorline_api::sftp::{RemoteFsFactory, TransferEngine};
use moorline_api::ssh::SessionManager;
use moorline_api::{KError, KResult};
use moorline_config::{OpenSshConfigImporter, SettingsFile};
use moorline_forward::{ForwardDeps, SshForwardManager};
use moorline_sftp::{SftpDeps, SftpFsFactory, SftpTransferEngine, TransferDeps};
use moorline_ssh::{SshDeps, SshOptions, SshSessionManager};
use moorline_term::{PtyShells, TuiProfileSet, WeztermTerminals};
use moorline_vault::{DeviceKeyStore, KdfParams, OsKeyring, VaultConfig, VaultParts};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::broadcast;

/// What a caller may choose about the backends; the app takes [`BackendOptions::default`].
/// Tests keep the vault key out of the OS keyring, make the master password cheap to check and
/// keep the user's own SSH agent and keys out of the way.
pub struct BackendOptions {
    /// Where "remember on this device" keeps the vault key.
    pub device_keys: Arc<dyn DeviceKeyStore>,
    /// Cost of the master password.
    pub kdf: KdfParams,
    /// SSH behaviour: system agent, default keys, timeouts.
    pub ssh: SshOptions,
}

impl Default for BackendOptions {
    fn default() -> Self {
        Self {
            device_keys: Arc::new(OsKeyring),
            kdf: KdfParams::default(),
            ssh: SshOptions::default(),
        }
    }
}

/// The core on the real backends: one event bus of [`EVENT_BUS_CAPACITY`], the vault in
/// `config.data_dir` (locked, or uninitialized on a first start), `settings.toml` and TUI
/// profiles in `config.config_dir`. Call it inside the tokio runtime the core will run on.
pub async fn open(config: CoreConfig) -> KResult<Core> {
    open_with(config, BackendOptions::default()).await
}

/// [`open`] with the caller's [`BackendOptions`].
pub async fn open_with(config: CoreConfig, options: BackendOptions) -> KResult<Core> {
    let (events, _) = broadcast::channel::<CoreEvent>(EVENT_BUS_CAPACITY);
    let vault = moorline_vault::open(VaultConfig {
        data_dir: config.data_dir.clone(),
        events: events.clone(),
        kdf: options.kdf,
        device_keys: options.device_keys,
    })
    .await?;
    let settings: Arc<dyn SettingsStore> =
        Arc::new(SettingsFile::open(config.config_dir.clone(), events.clone()).await?);
    let network = Network::open(&vault, config.interaction, &settings, options.ssh, &events)?;
    let tui_profiles = load_profiles(&config.config_dir).await?;
    let agent = Arc::new(AgentServiceImpl::new(AgentDeps {
        hosts: vault.hosts.clone(),
        sessions: network.sessions.clone(),
        fs: network.fs.clone(),
        transfers: network.transfers.clone(),
        forwards: network.forwards.clone(),
        audit: vault.audit.clone(),
        approver: config.approver,
        events: events.clone(),
        config_dir: config.config_dir,
        data_dir: config.data_dir,
    }));
    Ok(Core {
        vault: vault.vault,
        hosts: vault.hosts,
        identities: vault.identities,
        known_hosts: vault.known_hosts,
        audit: vault.audit,
        ssh_config: Arc::new(OpenSshConfigImporter::new()),
        settings,
        sessions: network.sessions,
        fs: network.fs,
        transfers: network.transfers,
        forwards: network.forwards,
        terminals: Arc::new(WeztermTerminals::new()),
        tui_profiles: Arc::new(tui_profiles),
        local_shells: Arc::new(PtyShells::new()),
        agent,
        events,
    })
}

/// Everything that talks to servers: sessions, file systems, transfers, forwards.
struct Network {
    sessions: Arc<dyn SessionManager>,
    fs: Arc<dyn RemoteFsFactory>,
    transfers: Arc<dyn TransferEngine>,
    forwards: Arc<dyn ForwardManager>,
}

impl Network {
    fn open(
        vault: &VaultParts,
        interaction: Arc<dyn Interaction>,
        settings: &Arc<dyn SettingsStore>,
        ssh: SshOptions,
        events: &broadcast::Sender<CoreEvent>,
    ) -> KResult<Self> {
        let sessions: Arc<dyn SessionManager> = Arc::new(SshSessionManager::new(SshDeps {
            hosts: vault.hosts.clone(),
            identities: vault.identities.clone(),
            secrets: vault.secrets.clone(),
            known_hosts: vault.known_hosts.clone(),
            interaction,
            events: events.clone(),
            options: ssh,
        }));
        let fs = Arc::new(SftpFsFactory::new(SftpDeps {
            sessions: sessions.clone(),
            events: events.clone(),
        }));
        let transfers = Arc::new(SftpTransferEngine::new(TransferDeps {
            sessions: sessions.clone(),
            hosts: vault.hosts.clone(),
            settings: settings.clone(),
            events: events.clone(),
        }));
        let forwards = Arc::new(SshForwardManager::new(ForwardDeps {
            sessions: sessions.clone(),
            hosts: vault.hosts.clone(),
            events: events.clone(),
        })?);
        Ok(Self {
            sessions,
            fs,
            transfers,
            forwards,
        })
    }
}

/// The built-in TUI profiles and the user's in `<config>/profiles`; files that do not parse are
/// skipped with a warning.
async fn load_profiles(config_dir: &Path) -> KResult<TuiProfileSet> {
    let dir = config_dir.join(PROFILES_DIR_NAME);
    let profiles = tokio::task::spawn_blocking(move || TuiProfileSet::load(&dir))
        .await
        .map_err(|e| KError::Internal(format!("reading TUI profiles: {e}")))?;
    for problem in profiles.problems() {
        tracing::warn!(?problem, "a TUI profile was skipped");
    }
    Ok(profiles)
}
