//! [`World`]: the fake core with two in-memory SFTP servers, the real factory and engine.

use super::served::ServedSessions;
use moorline_api::ids::HostId;
use moorline_api::ids::TransferId;
use moorline_api::settings::{Settings, SettingsStore};
use moorline_api::sftp::{
    RemoteFs, RemoteFsFactory, TransferEngine, TransferProgress, TransferState,
};
use moorline_api::ssh::{ConnectOptions, SessionLease, SessionManager};
use moorline_sftp::{SftpDeps, SftpFsFactory, SftpTransferEngine, TransferDeps};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::{Fixtures, new_host};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct World {
    pub fake: FakeCore,
    pub sessions: Arc<ServedSessions>,
    pub factory: Arc<SftpFsFactory>,
    pub engine: Arc<SftpTransferEngine>,
    pub a: HostId,
    pub b: HostId,
}

impl World {
    pub async fn new() -> Self {
        Self::with_settings(Settings::default()).await
    }

    pub async fn with_settings(settings: Settings) -> Self {
        let fake = FakeCore::builder().fixtures(Fixtures::empty()).build();
        fake.settings.update(settings).await.unwrap();
        let (mut a, mut b) = (
            new_host("server-a", "a.test"),
            new_host("server-b", "b.test"),
        );
        // An identity makes the fake log in without asking for a password.
        a.identity = Some(moorline_api::ids::IdentityId::new());
        b.identity = a.identity;
        fake.core.hosts.upsert_host(a.clone()).await.unwrap();
        fake.core.hosts.upsert_host(b.clone()).await.unwrap();
        let sessions = Arc::new(ServedSessions::new(Arc::clone(&fake.sessions)));
        let factory = Arc::new(SftpFsFactory::new(SftpDeps {
            sessions: Arc::clone(&sessions) as Arc<dyn SessionManager>,
            events: fake.core.events.clone(),
        }));
        let engine = Arc::new(SftpTransferEngine::new(TransferDeps {
            sessions: Arc::clone(&sessions) as Arc<dyn SessionManager>,
            hosts: Arc::clone(&fake.core.hosts),
            settings: Arc::clone(&fake.core.settings),
            events: fake.core.events.clone(),
        }));
        Self {
            fake,
            sessions,
            factory,
            engine,
            a: a.id,
            b: b.id,
        }
    }

    /// A lease on the shared session of `host` and its file system.
    pub async fn fs(&self, host: HostId) -> (SessionLease, Arc<dyn RemoteFs>) {
        let options = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = self.sessions.connect(host, options).await.unwrap();
        let fs = self.factory.fs(lease.id).await.unwrap();
        (lease, fs)
    }

    pub fn server(&self, host: HostId) -> super::memory::MemoryServer {
        self.sessions.server(host)
    }

    /// Waits until the transfer has finished.
    pub async fn wait(&self, id: TransferId) -> TransferProgress {
        wait_finished(self.engine.as_ref(), id, Duration::from_secs(60)).await
    }
}

/// Polls `engine` until transfer `id` is done, failed or cancelled.
pub async fn wait_finished(
    engine: &dyn TransferEngine,
    id: TransferId,
    limit: Duration,
) -> TransferProgress {
    let deadline = Instant::now() + limit;
    loop {
        let progress = engine.status(id).expect("the engine knows the transfer");
        if matches!(
            progress.state,
            TransferState::Done | TransferState::Failed { .. } | TransferState::Cancelled
        ) {
            return progress;
        }
        assert!(
            Instant::now() < deadline,
            "transfer still {:?}",
            progress.state
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
