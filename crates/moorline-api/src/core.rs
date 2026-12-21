//! The composition: every service the app, the agent bridge and the UI need, as trait objects.
//! `moorline_core::open` builds it from the real backends, `moorline_testkit::fake_core` from
//! in-memory fakes. UI crates receive a [`Core`] and never name a backend type.

use crate::agent::{AgentService, Approver};
use crate::event::CoreEvent;
use crate::forward::ForwardManager;
use crate::interact::Interaction;
use crate::settings::SettingsStore;
use crate::sftp::{RemoteFsFactory, TransferEngine};
use crate::ssh::SessionManager;
use crate::store::{AuditLog, HostStore, IdentityStore, KnownHosts, SshConfigImporter, Vault};
use crate::term::{LocalShellSpawner, TerminalFactory, TuiProfiles};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::broadcast;

/// Everything the app and the agent bridge need. Cheap to clone. Secret getters
/// ([`crate::store::SecretSource`]) are deliberately absent: only `moorline-ssh` and the window's
/// keys page receive them.
///
/// Runtime: the backends need tokio (sockets, timers, spawned tasks). The app builds one
/// multi-thread runtime, calls `moorline_core::open` inside it and keeps it entered on the UI
/// thread (`Runtime::enter`) for as long as views live. A UI crate runs core futures on
/// `tokio::runtime::Handle::current()`, taken when its view is created.
#[derive(Clone)]
pub struct Core {
    pub vault: Arc<dyn Vault>,
    pub hosts: Arc<dyn HostStore>,
    pub identities: Arc<dyn IdentityStore>,
    pub known_hosts: Arc<dyn KnownHosts>,
    pub audit: Arc<dyn AuditLog>,
    pub ssh_config: Arc<dyn SshConfigImporter>,
    pub settings: Arc<dyn SettingsStore>,
    pub sessions: Arc<dyn SessionManager>,
    pub fs: Arc<dyn RemoteFsFactory>,
    pub transfers: Arc<dyn TransferEngine>,
    pub forwards: Arc<dyn ForwardManager>,
    pub terminals: Arc<dyn TerminalFactory>,
    pub tui_profiles: Arc<dyn TuiProfiles>,
    pub local_shells: Arc<dyn LocalShellSpawner>,
    pub agent: Arc<dyn AgentService>,
    /// The one event bus (capacity [`crate::event::EVENT_BUS_CAPACITY`]).
    pub events: broadcast::Sender<CoreEvent>,
}

/// Where data lives and which human-facing callbacks to use. Input of `moorline_core::open`.
pub struct CoreConfig {
    /// Default: `dirs::data_dir()/moorline`. Holds `vault.sqlite`.
    pub data_dir: PathBuf,
    /// Default: `dirs::config_dir()/moorline`. Holds `settings.toml`, `agent.token`, `app_path`, `profiles/`.
    pub config_dir: PathBuf,
    pub interaction: Arc<dyn Interaction>,
    pub approver: Arc<dyn Approver>,
    /// `--headless-agent`: no window; `interaction` and `approver` refuse everything.
    pub headless: bool,
}
