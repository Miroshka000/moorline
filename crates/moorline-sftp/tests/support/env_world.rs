//! [`EnvWorld`]: the real factory and engine over [`TestenvSessions`] (target-a and target-b of
//! the docker testenv), with the testkit's host and settings stores.

use super::testenv::TestenvSessions;
use moorline_api::ids::HostId;
use moorline_api::settings::{Settings, SettingsStore};
use moorline_api::sftp::{RemoteFs, RemoteFsFactory};
use moorline_api::ssh::{ConnectOptions, SessionLease, SessionManager};
use moorline_sftp::{SftpDeps, SftpFsFactory, SftpTransferEngine, TransferDeps};
use moorline_testkit::FakeCore;
use moorline_testkit::env::{Server, TestEnv, USER};
use moorline_testkit::fixtures::Fixtures;
use std::sync::Arc;
use std::time::Duration;

/// How long the testenv may take to answer at the start of a test.
const READY: Duration = Duration::from_secs(60);

pub struct EnvWorld {
    pub fake: FakeCore,
    pub sessions: Arc<TestenvSessions>,
    pub factory: Arc<SftpFsFactory>,
    pub engine: Arc<SftpTransferEngine>,
    pub a: HostId,
    pub b: HostId,
}

impl EnvWorld {
    /// `a` is target-a, `b` is target-b.
    pub async fn new(settings: Settings) -> Self {
        Self::on(settings, [Server::TargetA, Server::TargetB]).await
    }

    /// `a` and `b` are the given servers (they may be the same one).
    pub async fn on(settings: Settings, servers: [Server; 2]) -> Self {
        let env = TestEnv::from_env();
        env.wait_ready(READY).await.expect("testenv is up");
        let fake = FakeCore::builder().fixtures(Fixtures::empty()).build();
        fake.settings.update(settings).await.unwrap();
        let sessions = TestenvSessions::new(env.clone());
        let mut ids = Vec::new();
        for server in servers {
            let id = sessions.add(server);
            let mut host = env.host(server, USER);
            host.id = id;
            fake.core.hosts.upsert_host(host).await.unwrap();
            ids.push(id);
        }
        let as_manager = Arc::clone(&sessions) as Arc<dyn SessionManager>;
        let factory = Arc::new(SftpFsFactory::new(SftpDeps {
            sessions: Arc::clone(&as_manager),
            events: fake.core.events.clone(),
        }));
        let engine = Arc::new(SftpTransferEngine::new(TransferDeps {
            sessions: as_manager,
            hosts: Arc::clone(&fake.core.hosts),
            settings: Arc::clone(&fake.core.settings),
            events: fake.core.events.clone(),
        }));
        Self {
            fake,
            sessions,
            factory,
            engine,
            a: ids[0],
            b: ids[1],
        }
    }

    pub fn env(&self) -> &TestEnv {
        self.sessions.env()
    }

    /// A lease on a shared session of `host` and its file system.
    pub async fn fs(&self, host: HostId) -> (SessionLease, Arc<dyn RemoteFs>) {
        let options = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = self.sessions.connect(host, options).await.unwrap();
        let fs = self.factory.fs(lease.id).await.unwrap();
        (lease, fs)
    }

    /// A fresh `p2-` folder under `/tmp` on `host`, for one test.
    pub async fn scratch(&self, fs: &dyn RemoteFs, name: &str) -> String {
        let dir = format!("/tmp/r3-sftp-{name}-{}", uuid_like());
        fs.mkdir(&dir, true).await.unwrap();
        dir
    }
}

/// A short random suffix.
pub fn uuid_like() -> String {
    format!("{:08x}", rand::random::<u32>())
}
