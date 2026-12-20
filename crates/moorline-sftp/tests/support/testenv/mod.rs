//! [`TestenvSessions`]: a minimal `SessionManager` on russh for the docker testenv, standing in
//! for moorline-ssh (P1, built in the same round): the test key logs in, host keys are checked
//! against the committed ones, and only `connect` and `open_subsystem` do real work. Every
//! connection's wire can be cut, which drops only that connection.

use super::cuttable::{Cut, Cuttable};

mod manager;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{SessionInfo, SessionLease};
use moorline_api::{KError, KResult};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use russh::client::{self, Handle};
use russh::keys::{PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use tokio::net::TcpStream;

/// Accepts only the server's committed host key.
struct Client {
    expected: PublicKey,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(
            matches!(key, PublicKeyOrCertificate::PublicKey { key, .. } if key.key_data() == self.expected.key_data()),
        )
    }
}

struct Live {
    info: SessionInfo,
    handle: Handle<Client>,
    cut: Cut,
    hold: Mutex<Weak<Hold>>,
}

type Sessions = Arc<Mutex<HashMap<SessionId, Arc<Live>>>>;

/// Dropped with the last lease: the connection ends.
struct Hold {
    session: SessionId,
    sessions: Weak<Mutex<HashMap<SessionId, Arc<Live>>>>,
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(sessions) = self.sessions.upgrade()
            && let Some(live) = sessions
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(&self.session)
        {
            live.cut.cut();
        }
    }
}

pub struct TestenvSessions {
    env: TestEnv,
    key: Arc<PrivateKey>,
    hosts: Mutex<HashMap<HostId, Server>>,
    sessions: Sessions,
    connects: AtomicUsize,
    /// While set, `connect` fails as if the network were down.
    offline: AtomicBool,
}

fn connection_error(error: impl std::fmt::Debug) -> KError {
    KError::Connection(format!("{error:?}"))
}

impl TestenvSessions {
    pub fn new(env: TestEnv) -> Arc<Self> {
        let text = env.private_key(TestKey::Ed25519).unwrap();
        let key = russh::keys::decode_secret_key(&text, None).unwrap();
        Arc::new(Self {
            env,
            key: Arc::new(key),
            hosts: Mutex::new(HashMap::new()),
            sessions: Arc::default(),
            connects: AtomicUsize::new(0),
            offline: AtomicBool::new(false),
        })
    }

    pub fn env(&self) -> &TestEnv {
        &self.env
    }

    /// A host id that connects to `server` as the test user.
    pub fn add(&self, server: Server) -> HostId {
        let id = HostId::new();
        self.hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, server);
        id
    }

    pub fn connects(&self) -> usize {
        self.connects.load(Ordering::SeqCst)
    }

    /// While `offline`, new connections fail like a network that is down.
    pub fn set_offline(&self, offline: bool) {
        self.offline.store(offline, Ordering::SeqCst);
    }

    fn live(&self, session: SessionId) -> KResult<Arc<Live>> {
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&session)
            .cloned()
            .ok_or_else(|| KError::NotFound(format!("session {session}")))
    }

    /// Cuts the wire of every connection to `host`, like a network failure.
    pub fn cut_host(&self, host: HostId) {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.retain(|_, live| {
            let keep = live.info.host != host;
            if !keep {
                live.cut.cut();
            }
            keep
        });
    }

    fn lease(&self, live: &Arc<Live>) -> SessionLease {
        let mut hold = live.hold.lock().unwrap_or_else(PoisonError::into_inner);
        let strong = hold.upgrade().unwrap_or_else(|| {
            let new = Arc::new(Hold {
                session: live.info.id,
                sessions: Arc::downgrade(&self.sessions),
            });
            *hold = Arc::downgrade(&new);
            new
        });
        SessionLease::new(live.info.id, strong)
    }

    async fn open(&self, host: HostId, server: Server) -> KResult<Arc<Live>> {
        let tcp = TcpStream::connect((self.env.host.as_str(), self.env.port(server)))
            .await
            .map_err(connection_error)?;
        tcp.set_nodelay(true).map_err(connection_error)?;
        let (stream, cut) = Cuttable::new(tcp);
        let line = self.env.host_key(server).map_err(connection_error)?;
        let expected = PublicKey::from_openssh(&line).map_err(connection_error)?;
        let config = Arc::new(client::Config {
            nodelay: true,
            ..client::Config::default()
        });
        let mut handle = client::connect_stream(config, stream, Client { expected })
            .await
            .map_err(connection_error)?;
        let key = PrivateKeyWithHashAlg::new(Arc::clone(&self.key), None);
        let auth = handle
            .authenticate_publickey(USER, key)
            .await
            .map_err(connection_error)?;
        if !auth.success() {
            return Err(KError::AuthFailed("publickey".to_owned()));
        }
        let info = SessionInfo {
            id: SessionId::new(),
            host,
            state: SessionState::Connected,
            server_version: None,
            remote_os: None,
            connected_at: Some(chrono::Utc::now()),
        };
        Ok(Arc::new(Live {
            info,
            handle,
            cut,
            hold: Mutex::new(Weak::new()),
        }))
    }
}
