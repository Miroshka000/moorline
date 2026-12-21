//! The core an e2e test runs on, wired the way `moorline_core::open` wires it: the real SSH,
//! SFTP, transfer and forward backends over testkit stores (hosts, identities, known hosts,
//! audit, settings). Every testenv host logs in with the test key, its host key is pinned to the
//! committed one, and any other question is refused, as in headless mode.

use chrono::Utc;
use moorline_api::agent::AgentMode;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, Identity, IdentityKind, KnownHost};
use moorline_api::secret::SecretBytes;
use moorline_forward::{ForwardDeps, SshForwardManager};
use moorline_sftp::{SftpDeps, SftpFsFactory, SftpTransferEngine, TransferDeps};
use moorline_ssh::{ReconnectPolicy, SshDeps, SshOptions, SshSessionManager, SystemAgent};
use moorline_testkit::FakeCore;
use moorline_testkit::env::{FISH_USER, Server, TCSH_USER, TestEnv, TestKey, USER};
use moorline_testkit::fixtures::{FixtureIdentity, Fixtures};
use std::sync::Arc;
use std::time::Duration;

/// Labels of the testenv hosts the agent knows.
pub const TARGET_A: &str = "target-a";
pub const TARGET_B: &str = "target-b";
/// `target-b` as `fishuser` and `tcshuser`: their login shells read every command line first.
pub const FISH: &str = "target-b-fish";
pub const TCSH: &str = "target-b-tcsh";

/// The testenv hosts, all in `mode`, with the test key as their identity and their host keys
/// trusted.
pub fn testenv_fixtures(env: &TestEnv, mode: AgentMode) -> Fixtures {
    let key = test_key(env);
    let host = |server: Server, user: &str, label: &str| {
        let mut host = env.host(server, user);
        host.label = label.to_owned();
        host.agent_mode = mode;
        host.identity = Some(key.identity.id);
        (host, server)
    };
    let hosts = [
        host(Server::TargetA, USER, TARGET_A),
        host(Server::TargetB, USER, TARGET_B),
        host(Server::TargetB, FISH_USER, FISH),
        host(Server::TargetB, TCSH_USER, TCSH),
    ];
    let mut fixtures = Fixtures::empty();
    fixtures.known_hosts = hosts
        .iter()
        .map(|(host, server)| trusted(env, host, *server))
        .collect();
    fixtures.hosts = hosts.into_iter().map(|(host, _)| host).collect();
    fixtures.identities = vec![key];
    fixtures
}

fn test_key(env: &TestEnv) -> FixtureIdentity {
    let public_key = env.public_key(TestKey::Ed25519).expect("test public key");
    let private_key = env.private_key(TestKey::Ed25519).expect("test private key");
    FixtureIdentity {
        identity: Identity {
            id: IdentityId::new(),
            label: "testenv key".to_owned(),
            kind: IdentityKind::StoredKey {
                public_key,
                has_passphrase: false,
            },
            created_at: Utc::now(),
        },
        private_key: Some(SecretBytes::new(private_key.into_bytes())),
        secret: None,
    }
}

/// `server`'s committed ed25519 host key, trusted for `host`.
fn trusted(env: &TestEnv, host: &Host, server: Server) -> KnownHost {
    KnownHost {
        host: Some(host.id),
        endpoint: format!("{}:{}", host.address, host.port),
        key_type: "ssh-ed25519".to_owned(),
        fingerprint: env.host_key_fingerprint(server).expect("host key"),
        public_key: env.host_key(server).expect("host key"),
        first_seen: Utc::now(),
    }
}

/// The backends of one core, sharing `fake`'s stores and event bus.
pub struct Backends {
    pub ssh: Arc<SshSessionManager>,
    pub fs: Arc<SftpFsFactory>,
    pub transfers: Arc<SftpTransferEngine>,
    pub forwards: Arc<SshForwardManager>,
}

impl Backends {
    pub fn new(fake: &FakeCore) -> Self {
        let ssh = Arc::new(SshSessionManager::new(SshDeps {
            hosts: fake.hosts.clone(),
            identities: fake.identities.clone(),
            secrets: fake.identities.clone(),
            known_hosts: fake.known_hosts.clone(),
            interaction: Arc::clone(&fake.interaction),
            events: fake.core.events.clone(),
            options: ssh_options(),
        }));
        let fs = Arc::new(SftpFsFactory::new(SftpDeps {
            sessions: ssh.clone(),
            events: fake.core.events.clone(),
        }));
        let transfers = Arc::new(SftpTransferEngine::new(TransferDeps {
            sessions: ssh.clone(),
            hosts: fake.hosts.clone(),
            settings: fake.settings.clone(),
            events: fake.core.events.clone(),
        }));
        let forwards = SshForwardManager::new(ForwardDeps {
            sessions: ssh.clone(),
            hosts: fake.hosts.clone(),
            events: fake.core.events.clone(),
        })
        .expect("inside a tokio runtime");
        Self {
            ssh,
            fs,
            transfers,
            forwards: Arc::new(forwards),
        }
    }
}

/// The app's defaults without this machine's own keys and agent, and with quick reconnects.
fn ssh_options() -> SshOptions {
    SshOptions {
        system_agent: SystemAgent::Off,
        default_keys_dir: None,
        reconnect: ReconnectPolicy {
            first_delay: Duration::from_millis(200),
            max_delay: Duration::from_secs(2),
        },
        ..SshOptions::default()
    }
}
