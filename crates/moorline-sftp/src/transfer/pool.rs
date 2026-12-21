//! Dedicated transfer connections per host (`ConnectOptions { reuse: false }`), each with its
//! own SFTP channel, so a transfer never slows the terminals on the shared session.

use crate::channel::{SFTP_SUBSYSTEM, SftpChannel};
use crate::sync::locked;
use futures::future::try_join_all;
use moorline_api::KResult;
use moorline_api::ids::HostId;
use moorline_api::settings::MAX_TRANSFER_CONNECTIONS_PER_HOST;
use moorline_api::ssh::{ConnectOptions, SessionLease, SessionManager};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// Connections of a host no transfer uses are closed after this long.
const IDLE_CLOSE: Duration = Duration::from_secs(60);
/// How long opening one transfer connection may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// Every host's connections.
pub(crate) struct ConnectionPool {
    inner: Arc<PoolInner>,
}

struct PoolInner {
    sessions: Arc<dyn SessionManager>,
    hosts: Mutex<HashMap<HostId, Arc<HostPool>>>,
}

impl ConnectionPool {
    pub(crate) fn new(sessions: Arc<dyn SessionManager>) -> Self {
        Self {
            inner: Arc::new(PoolInner {
                sessions,
                hosts: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// The connections of `host` for one transfer; they stay open while any transfer uses them
    /// and [`IDLE_CLOSE`] after.
    pub(crate) fn host(&self, host: HostId) -> HostUse {
        let pool =
            {
                let mut hosts = locked(&self.inner.hosts);
                Arc::clone(hosts.entry(host).or_insert_with(|| {
                    Arc::new(HostPool::new(host, Arc::clone(&self.inner.sessions)))
                }))
            };
        pool.users.fetch_add(1, Ordering::SeqCst);
        pool.epoch.fetch_add(1, Ordering::SeqCst);
        HostUse {
            pool,
            owner: Arc::downgrade(&self.inner),
        }
    }
}

/// A transfer's hold on a host's connections.
pub(crate) struct HostUse {
    pool: Arc<HostPool>,
    owner: Weak<PoolInner>,
}

impl std::ops::Deref for HostUse {
    type Target = HostPool;

    fn deref(&self) -> &HostPool {
        &self.pool
    }
}

impl Drop for HostUse {
    fn drop(&mut self) {
        if self.pool.users.fetch_sub(1, Ordering::SeqCst) != 1 {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let epoch = self.pool.epoch.load(Ordering::SeqCst);
        let (owner, host) = (self.owner.clone(), self.pool.host);
        runtime.spawn(async move {
            tokio::time::sleep(IDLE_CLOSE).await;
            let Some(owner) = owner.upgrade() else {
                return;
            };
            let mut hosts = locked(&owner.hosts);
            let unused = hosts.get(&host).is_some_and(|pool| {
                pool.users.load(Ordering::SeqCst) == 0 && pool.epoch.load(Ordering::SeqCst) == epoch
            });
            if unused {
                hosts.remove(&host);
            }
        });
    }
}

/// One open connection with its SFTP channel.
struct Connection {
    lease: SessionLease,
    channel: Arc<SftpChannel>,
}

/// The transfer connections of one host, opened on demand.
pub(crate) struct HostPool {
    host: HostId,
    sessions: Arc<dyn SessionManager>,
    slots: Vec<tokio::sync::Mutex<Option<Connection>>>,
    next: AtomicUsize,
    users: AtomicUsize,
    /// Bumped by every new user, so an idle timer knows the pool was used since.
    epoch: AtomicU64,
}

impl HostPool {
    fn new(host: HostId, sessions: Arc<dyn SessionManager>) -> Self {
        let slots = (0..MAX_TRANSFER_CONNECTIONS_PER_HOST)
            .map(|_| tokio::sync::Mutex::new(None))
            .collect();
        Self {
            host,
            sessions,
            slots,
            next: AtomicUsize::new(0),
            users: AtomicUsize::new(0),
            epoch: AtomicU64::new(0),
        }
    }

    /// A live channel on one of the first `limit` connections, taking turns.
    pub(crate) async fn channel(&self, limit: usize) -> KResult<Arc<SftpChannel>> {
        let limit = limit.clamp(1, self.slots.len());
        let index = self.next.fetch_add(1, Ordering::Relaxed) % limit;
        self.channel_at(index).await
    }

    /// Live channels on `count` different connections.
    pub(crate) async fn channels(&self, count: usize) -> KResult<Vec<Arc<SftpChannel>>> {
        let count = count.clamp(1, self.slots.len());
        try_join_all((0..count).map(|index| self.channel_at(index))).await
    }

    /// The channel of connection `index`: opened if missing, reopened if its stream died (on
    /// the same session when the session manager reconnected it, else on a new connection).
    /// A channel given up because the server stopped answering always gets a new connection:
    /// the old one is most likely hung as a whole.
    async fn channel_at(&self, index: usize) -> KResult<Arc<SftpChannel>> {
        let mut slot = self.slots[index].lock().await;
        if let Some(connection) = slot.as_ref()
            && connection.channel.is_alive()
        {
            return Ok(Arc::clone(&connection.channel));
        }
        if let Some(old) = slot.take() {
            if old.channel.is_stalled() {
                self.drop_hung(old.lease);
            } else if let Ok(Ok(channel)) =
                tokio::time::timeout(CONNECT_TIMEOUT, self.open_channel(&old.lease)).await
            {
                *slot = Some(Connection {
                    lease: old.lease,
                    channel: Arc::clone(&channel),
                });
                return Ok(channel);
            }
        }
        let options = ConnectOptions {
            reuse: false,
            timeout: Some(CONNECT_TIMEOUT),
            initiator: None,
        };
        let lease = self.sessions.connect(self.host, options).await?;
        let channel = self.open_channel(&lease).await?;
        *slot = Some(Connection {
            lease,
            channel: Arc::clone(&channel),
        });
        Ok(channel)
    }

    /// Ends a dedicated connection that stopped answering, in the background: closing a hung
    /// connection may itself wait for its timeouts.
    fn drop_hung(&self, lease: SessionLease) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let sessions = Arc::clone(&self.sessions);
        runtime.spawn(async move {
            if let Err(error) = sessions.disconnect(lease.id).await {
                tracing::debug!(%error, "closing a transfer connection that stopped answering");
            }
        });
    }

    async fn open_channel(&self, lease: &SessionLease) -> KResult<Arc<SftpChannel>> {
        let io = self
            .sessions
            .open_subsystem(lease.id, SFTP_SUBSYSTEM)
            .await?;
        Ok(Arc::new(SftpChannel::start(io).await?))
    }
}
