//! Dedicated transfer connections per host (`ConnectOptions { reuse: false }`), each with its
//! own SFTP channel, so a transfer never slows the terminals on the shared session.

mod host_pool;

pub(crate) use host_pool::HostPool;

use crate::sync::locked;
use moorline_api::ids::HostId;
use moorline_api::ssh::SessionManager;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

/// Connections of a host no transfer uses are closed after this long.
const IDLE_CLOSE: Duration = Duration::from_secs(60);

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
