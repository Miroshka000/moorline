//! The rig of every test: a `Core` from `moorline_core::open_with` on fresh folders, with cheap
//! Argon2id, an in-memory device key store, scripted dialogs and SSH kept off the user's own
//! agent and keys.

pub mod forwards;
pub mod net;
pub mod relay;
pub mod servers;

use moorline_api::KResult;
use moorline_api::agent::CallContext;
use moorline_api::core::{Core, CoreConfig};
use moorline_api::secret::Secret;
use moorline_api::store::VaultStatus;
use moorline_core::{
    CoreOptions, DeviceKeyStore, KdfParams, MemoryKeyStore, ReconnectPolicy, SshOptions,
    SystemAgent,
};
use moorline_testkit::env::TestEnv;
use moorline_testkit::{AutoInteraction, ScriptedApprover};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// Master password of every test vault.
pub const MASTER: &str = "i1 correct horse battery staple";
/// How long one step of a test may take.
pub const STEP: Duration = Duration::from_secs(30);
/// Argon2id cheap enough for tests; the app uses `KdfParams::default()`.
const FAST_KDF: KdfParams = KdfParams {
    memory_kib: 64,
    iterations: 1,
    parallelism: 1,
};

pub fn secret(text: &str) -> Secret {
    Secret::new(text.to_owned())
}

/// Fresh config and data folders, the device key store and the dialogs; every `open` builds a
/// new `Core` on them, like a new run of the app.
pub struct Rig {
    folders: tempfile::TempDir,
    pub keys: Arc<MemoryKeyStore>,
    /// Trusts and saves host keys, answers prompts with the testenv password.
    pub interaction: Arc<AutoInteraction>,
    /// Allows every request unless a test scripts it otherwise.
    pub approver: Arc<ScriptedApprover>,
}

impl Rig {
    pub fn new() -> Self {
        let password = TestEnv::from_env().password().unwrap_or_default();
        Self {
            folders: tempfile::tempdir().expect("temp folder"),
            keys: Arc::new(MemoryKeyStore::new()),
            interaction: Arc::new(AutoInteraction::trusting(&password)),
            approver: Arc::new(ScriptedApprover::allowing()),
        }
    }

    /// A rig whose vault is created with [`MASTER`], remembered on this device, and open.
    pub async fn unlocked() -> (Self, Core) {
        let rig = Self::new();
        let core = rig.open().await;
        core.vault
            .initialize(secret(MASTER), true)
            .await
            .expect("initialize the vault");
        assert_eq!(core.vault.status(), VaultStatus::Unlocked);
        (rig, core)
    }

    pub fn config_dir(&self) -> PathBuf {
        self.folders.path().join("config")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.folders.path().join("data")
    }

    /// The window's core.
    pub async fn open(&self) -> Core {
        self.try_open(false, self.keys.clone())
            .await
            .expect("open the core")
    }

    /// The `--headless-agent` core, on the same rig's dialogs (which it must not use).
    pub async fn open_headless(&self) -> Core {
        self.try_open(true, self.keys.clone())
            .await
            .expect("open the headless core")
    }

    pub async fn try_open(
        &self,
        headless: bool,
        device_keys: Arc<dyn DeviceKeyStore>,
    ) -> KResult<Core> {
        let config = CoreConfig {
            data_dir: self.data_dir(),
            config_dir: self.config_dir(),
            interaction: self.interaction.clone(),
            approver: self.approver.clone(),
            headless,
        };
        moorline_core::open_with(config, options(device_keys)).await
    }
}

/// No system agent, no default keys, quick reconnects.
fn options(device_keys: Arc<dyn DeviceKeyStore>) -> CoreOptions {
    CoreOptions {
        device_keys,
        kdf: FAST_KDF,
        ssh: SshOptions {
            system_agent: SystemAgent::Off,
            default_keys_dir: None,
            reconnect: ReconnectPolicy {
                first_delay: Duration::from_millis(100),
                max_delay: Duration::from_secs(1),
            },
            ..SshOptions::default()
        },
    }
}

/// A fresh name for things a test leaves on a server or this machine.
pub fn unique(prefix: &str) -> String {
    format!("i1-{prefix}-{}", uuid::Uuid::new_v4().simple())
}

/// The MCP client the agent tests call as.
pub fn cx() -> CallContext {
    CallContext {
        client: "i1-test".into(),
    }
}
