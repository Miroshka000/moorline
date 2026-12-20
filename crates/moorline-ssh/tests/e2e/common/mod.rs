//! The rig of every e2e test: testkit fakes for the vault and the dialogs, the real
//! `SshSessionManager`, and the testenv's servers, users, keys and host keys.

pub mod logs;
pub mod relay;
pub mod test_agent;

use chrono::Utc;
use moorline_api::ids::{HostId, IdentityId, SessionId};
use moorline_api::interact::Interaction;
use moorline_api::model::{Host, IdentityKind, KnownHost};
use moorline_api::secret::{Secret, SecretBytes};
use moorline_api::ssh::{ConnectOptions, ExecOutput, ExecRequest, SessionLease, SessionManager};
use moorline_api::store::{HostStore, IdentityStore, KnownHosts};
use moorline_ssh::{ReconnectPolicy, SshDeps, SshOptions, SshSessionManager, SystemAgent};
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{Server, TestEnv, TestKey};
use moorline_testkit::fixtures::Fixtures;
use moorline_testkit::{AutoInteraction, FakeCore};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

/// How long one step of a test may take.
pub const STEP: Duration = Duration::from_secs(30);

pub struct Rig {
    pub env: TestEnv,
    pub fake: FakeCore,
    pub ssh: Arc<SshSessionManager>,
}

/// Defaults for tests: no system agent, no default keys, quick reconnects.
pub fn test_options() -> SshOptions {
    SshOptions {
        system_agent: SystemAgent::Off,
        default_keys_dir: None,
        reconnect: ReconnectPolicy {
            first_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(1),
        },
        ..SshOptions::default()
    }
}

/// Trusts host keys, answers every prompt with the test password, allows signatures.
pub fn trusting() -> Arc<AutoInteraction> {
    Arc::new(AutoInteraction::trusting(
        &TestEnv::from_env().password().unwrap(),
    ))
}

impl Rig {
    pub fn new() -> Self {
        Self::with(trusting(), test_options())
    }

    pub fn with(interaction: Arc<dyn Interaction>, options: SshOptions) -> Self {
        logs::capture();
        let fake = FakeCore::builder()
            .fixtures(Fixtures::empty())
            .interaction(interaction)
            .build();
        let deps = SshDeps {
            hosts: fake.hosts.clone(),
            identities: fake.identities.clone(),
            secrets: fake.identities.clone(),
            known_hosts: fake.known_hosts.clone(),
            interaction: Arc::clone(&fake.interaction),
            events: fake.core.events.clone(),
            options,
        };
        Self {
            env: TestEnv::from_env(),
            ssh: Arc::new(SshSessionManager::new(deps)),
            fake,
        }
    }

    pub fn events(&self) -> EventProbe {
        EventProbe::new(&self.fake.core.events)
    }

    /// A vault identity with one of the test keys (the passphrase stored with it).
    pub async fn key(&self, key: TestKey) -> IdentityId {
        let (kind, secret) = match key {
            TestKey::Certificate => (
                IdentityKind::Certificate {
                    public_key: self.env.public_key(key).unwrap(),
                    certificate: self.env.certificate().unwrap(),
                },
                None,
            ),
            TestKey::Ed25519Passphrase => (
                IdentityKind::StoredKey {
                    public_key: self.env.public_key(key).unwrap(),
                    has_passphrase: true,
                },
                Some(Secret::new(self.env.passphrase().unwrap())),
            ),
            _ => (
                IdentityKind::StoredKey {
                    public_key: self.env.public_key(key).unwrap(),
                    has_passphrase: false,
                },
                None,
            ),
        };
        let private = SecretBytes::new(self.env.private_key(key).unwrap().into_bytes());
        let label = format!("{key:?}");
        self.fake
            .identities
            .add_identity(label, kind, Some(private), secret)
            .await
            .unwrap()
    }

    /// A `Password` identity with `password`.
    pub async fn password_identity(&self, password: &str) -> IdentityId {
        let secret = Some(Secret::new(password.to_owned()));
        let label = "password".to_owned();
        self.fake
            .identities
            .add_identity(label, IdentityKind::Password, None, secret)
            .await
            .unwrap()
    }

    /// Saves `host` and trusts `server`'s host key for it.
    pub async fn save(&self, host: Host, server: Server) -> Host {
        self.fake.hosts.upsert_host(host.clone()).await.unwrap();
        self.trust(&host, server).await;
        host
    }

    /// A saved host straight on `server` as `user`, trusted, with `identity`.
    pub async fn host(&self, server: Server, user: &str, identity: Option<IdentityId>) -> Host {
        let mut host = self.env.host(server, user);
        host.identity = identity;
        self.save(host, server).await
    }

    pub async fn trust(&self, host: &Host, server: Server) {
        let entry = KnownHost {
            host: Some(host.id),
            endpoint: endpoint(host),
            key_type: "ssh-ed25519".into(),
            fingerprint: self.env.host_key_fingerprint(server).unwrap(),
            public_key: self.env.host_key(server).unwrap(),
            first_seen: Utc::now(),
        };
        self.fake.known_hosts.save(entry).await.unwrap();
    }

    pub async fn connect(&self, host: HostId) -> SessionLease {
        let opts = ConnectOptions {
            reuse: false,
            timeout: Some(STEP),
            initiator: None,
        };
        self.ssh.connect(host, opts).await.unwrap()
    }

    pub async fn run(&self, session: SessionId, command: &str) -> ExecOutput {
        self.ssh.exec(session, request(command)).await.unwrap()
    }
}

/// `host:port` as the manager keys host keys.
pub fn endpoint(host: &Host) -> String {
    format!("{}:{}", host.address, host.port)
}

pub fn request(command: &str) -> ExecRequest {
    ExecRequest {
        command: command.to_owned(),
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        timeout_secs: Some(STEP.as_secs()),
        pty: false,
        max_output_bytes: None,
    }
}

/// A fresh name for things a test leaves on a server.
pub fn unique(prefix: &str) -> String {
    format!("p1-{prefix}-{}", uuid::Uuid::new_v4().simple())
}
