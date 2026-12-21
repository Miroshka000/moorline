//! What [`crate::SshSessionManager`] is built from and how it behaves.

use moorline_api::event::CoreEvent;
use moorline_api::interact::Interaction;
use moorline_api::store::{HostStore, IdentityStore, KnownHosts, SecretSource};
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;

/// Network time a connect may take when `ConnectOptions::timeout` is `None`.
pub const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(20);
/// SSH keepalive interval of hosts without `keepalive_secs`.
pub const DEFAULT_KEEPALIVE: Duration = Duration::from_secs(15);
/// How long a session nobody holds stays up.
pub const DEFAULT_IDLE_DISCONNECT: Duration = Duration::from_secs(30);

/// Dependencies of [`crate::SshSessionManager::new`]. `SecretSource` reaches only this crate.
pub struct SshDeps {
    /// Hosts, jump chains and the agent settings behind signature confirmations.
    pub hosts: Arc<dyn HostStore>,
    /// Identity kinds (stored key, key file, password, agent, certificate); the secret material
    /// itself comes from `secrets`.
    pub identities: Arc<dyn IdentityStore>,
    /// Private keys, passwords and passphrases of identities.
    pub secrets: Arc<dyn SecretSource>,
    /// Trusted host keys, by `HostId`.
    pub known_hosts: Arc<dyn KnownHosts>,
    /// Host key, password and signature questions to the user.
    pub interaction: Arc<dyn Interaction>,
    /// The core event bus.
    pub events: broadcast::Sender<CoreEvent>,
    /// Behaviour; `SshOptions::default()` in the app.
    pub options: SshOptions,
}

impl fmt::Debug for SshDeps {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SshDeps")
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

/// Where the system SSH agent listens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemAgent {
    /// `SSH_AUTH_SOCK` on Unix; on Windows the OpenSSH agent pipe, then Pageant.
    Auto,
    /// No system agent.
    Off,
    /// A Unix socket, or a Windows named pipe such as `\\.\pipe\openssh-ssh-agent`.
    Path(PathBuf),
}

/// Delays between reconnect attempts: doubling from `first_delay` up to `max_delay`, each one
/// jittered, the capped ones too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReconnectPolicy {
    /// Wait before the first attempt (before jitter).
    pub first_delay: Duration,
    /// Longest wait between attempts (before jitter).
    pub max_delay: Duration,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            first_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(30),
        }
    }
}

/// Behaviour of the SSH backend; [`SshOptions::default`] is what the app uses.
#[derive(Debug, Clone)]
pub struct SshOptions {
    /// The agent tried after the host identity, and behind the forwarded agent.
    pub system_agent: SystemAgent,
    /// Folder of the default keys (`id_ed25519`, `id_ecdsa`, `id_rsa`); `None` skips them.
    pub default_keys_dir: Option<PathBuf>,
    /// Network time of a connect without `ConnectOptions::timeout`; time spent waiting for a
    /// human (host key, password) is not counted.
    pub connect_timeout: Duration,
    /// SSH keepalive interval of hosts without `keepalive_secs`.
    pub keepalive: Duration,
    /// How long a session stays up after its last lease and channel are gone.
    pub idle_disconnect: Duration,
    /// Delays between reconnect attempts.
    pub reconnect: ReconnectPolicy,
}

impl Default for SshOptions {
    fn default() -> Self {
        Self {
            system_agent: SystemAgent::Auto,
            default_keys_dir: dirs::home_dir().map(|home| home.join(".ssh")),
            connect_timeout: DEFAULT_CONNECT_TIMEOUT,
            keepalive: DEFAULT_KEEPALIVE,
            idle_disconnect: DEFAULT_IDLE_DISCONNECT,
            reconnect: ReconnectPolicy::default(),
        }
    }
}
