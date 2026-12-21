//! A test-only `SessionManager` over russh with just what forwards use: sessions with leases,
//! `direct-tcpip`, `tcpip-forward` and a hook that drops a connection and reconnects it under
//! the same id, publishing `SessionState` like the real one. Not `moorline-ssh`: that crate is
//! another package; it runs the same e2e behind the same trait once wired in.

use super::client::{Client, Routes, dial};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::{HostId, SessionId};
use moorline_api::model::Host;
use moorline_api::ssh::{
    ChannelIo, ConnectOptions, ExecOutput, ExecRequest, ExecStream, PtyRequest,
    RemoteForwardListener, SessionInfo, SessionLease, SessionManager, ShellHandle,
};
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use moorline_testkit::env::TestEnv;
use russh::Disconnect;
use russh::client::Handle;
use russh::keys::PrivateKey;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::sync::{broadcast, mpsc};

/// A session without leases ends after this long.
const IDLE_DISCONNECT: Duration = Duration::from_secs(2);
/// Remote connections queued per forward.
const FORWARD_BACKLOG: usize = 16;

struct Connection {
    host: Host,
    /// `None` while reconnecting.
    handle: Mutex<Option<Arc<Handle<Client>>>>,
    routes: Routes,
    state: Mutex<SessionState>,
    hold: Mutex<Weak<Hold>>,
    connected_at: DateTime<Utc>,
}

struct Hold {
    session: SessionId,
    ssh: Weak<Inner>,
}

impl Drop for Hold {
    fn drop(&mut self) {
        let (Some(ssh), Ok(runtime)) = (self.ssh.upgrade(), tokio::runtime::Handle::try_current())
        else {
            return;
        };
        let session = self.session;
        runtime.spawn(async move {
            tokio::time::sleep(IDLE_DISCONNECT).await;
            let unused = ssh
                .connection(session)
                .is_ok_and(|conn| conn.hold.lock().unwrap().strong_count() == 0);
            if unused {
                ssh.end(session, Some("idle".into())).await;
            }
        });
    }
}

struct Inner {
    env: TestEnv,
    hosts: Arc<dyn HostStore>,
    events: broadcast::Sender<CoreEvent>,
    key: Arc<PrivateKey>,
    sessions: Mutex<HashMap<SessionId, Arc<Connection>>>,
}

/// See the module doc.
pub struct TestSsh(Arc<Inner>);

impl TestSsh {
    pub fn new(
        env: TestEnv,
        hosts: Arc<dyn HostStore>,
        events: broadcast::Sender<CoreEvent>,
        key: Arc<PrivateKey>,
    ) -> Self {
        Self(Arc::new(Inner {
            env,
            hosts,
            events,
            key,
            sessions: Mutex::default(),
        }))
    }

    /// The network drops under `session`: `Reconnecting`, every channel and server listener of
    /// the old connection is gone, a new connection logs in, `Connected` under the same id.
    pub async fn drop_connection(&self, session: SessionId) -> KResult<()> {
        let conn = self.0.connection(session)?;
        let old = conn.handle.lock().unwrap().take();
        self.0
            .set_state(session, &conn, SessionState::Reconnecting { attempt: 1 });
        conn.routes.clear();
        if let Some(old) = old {
            let _gone_anyway = old.disconnect(Disconnect::ByApplication, "", "en").await;
        }
        let handle = dial(&self.0.env, &conn.host, &self.0.key, conn.routes.clone()).await?;
        *conn.handle.lock().unwrap() = Some(Arc::new(handle));
        self.0.set_state(session, &conn, SessionState::Connected);
        Ok(())
    }
}

impl Inner {
    fn connection(&self, session: SessionId) -> KResult<Arc<Connection>> {
        self.sessions
            .lock()
            .unwrap()
            .get(&session)
            .cloned()
            .ok_or_else(|| KError::NotFound(format!("session {session}")))
    }

    fn handle(&self, session: SessionId) -> KResult<Arc<Handle<Client>>> {
        let conn = self.connection(session)?;
        let handle = conn.handle.lock().unwrap().clone();
        handle.ok_or(KError::Disconnected)
    }

    fn publish(&self, session: SessionId, host: HostId, state: SessionState) {
        let _no_subscribers = self.events.send(CoreEvent::SessionState {
            session,
            host,
            state,
        });
    }

    fn set_state(&self, session: SessionId, conn: &Connection, state: SessionState) {
        *conn.state.lock().unwrap() = state.clone();
        self.publish(session, conn.host.id, state);
    }

    fn lease(self: &Arc<Self>, session: SessionId, conn: &Connection) -> SessionLease {
        let mut hold = conn.hold.lock().unwrap();
        let shared = hold.upgrade().unwrap_or_else(|| {
            let fresh = Arc::new(Hold {
                session,
                ssh: Arc::downgrade(self),
            });
            *hold = Arc::downgrade(&fresh);
            fresh
        });
        SessionLease::new(session, shared)
    }

    fn reusable(&self, host: HostId) -> Option<(SessionId, Arc<Connection>)> {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .find(|(_, conn)| {
                conn.host.id == host && *conn.state.lock().unwrap() == SessionState::Connected
            })
            .map(|(id, conn)| (*id, Arc::clone(conn)))
    }

    async fn end(&self, session: SessionId, reason: Option<String>) {
        let Some(conn) = self.sessions.lock().unwrap().remove(&session) else {
            return;
        };
        conn.routes.clear();
        let handle = conn.handle.lock().unwrap().take();
        if let Some(handle) = handle {
            let _gone_anyway = handle.disconnect(Disconnect::ByApplication, "", "en").await;
        }
        self.set_state(session, &conn, SessionState::Disconnected { reason });
    }
}

fn unsupported<T>() -> KResult<T> {
    Err(KError::Unsupported(
        "the e2e session manager only forwards".into(),
    ))
}

fn channel_error(error: russh::Error) -> KError {
    KError::Connection(error.to_string())
}

#[async_trait]
impl SessionManager for TestSsh {
    async fn connect(&self, host: HostId, opts: ConnectOptions) -> KResult<SessionLease> {
        let host = self.0.hosts.host(host).await?;
        if opts.reuse
            && let Some((session, conn)) = self.0.reusable(host.id)
        {
            return Ok(self.0.lease(session, &conn));
        }
        let session = SessionId::new();
        self.0.publish(
            session,
            host.id,
            SessionState::Connecting { via_jump: None },
        );
        let routes = Routes::default();
        let handle = match dial(&self.0.env, &host, &self.0.key, routes.clone()).await {
            Ok(handle) => handle,
            Err(error) => {
                let reason = Some(error.to_string());
                self.0
                    .publish(session, host.id, SessionState::Disconnected { reason });
                return Err(error);
            }
        };
        let conn = Arc::new(Connection {
            host,
            handle: Mutex::new(Some(Arc::new(handle))),
            routes,
            state: Mutex::new(SessionState::Connected),
            hold: Mutex::new(Weak::new()),
            connected_at: Utc::now(),
        });
        self.0
            .sessions
            .lock()
            .unwrap()
            .insert(session, Arc::clone(&conn));
        self.0
            .publish(session, conn.host.id, SessionState::Connected);
        Ok(self.0.lease(session, &conn))
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        self.0.connection(session)?;
        self.0.end(session, None).await;
        Ok(())
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.0
            .sessions
            .lock()
            .unwrap()
            .iter()
            .map(|(id, conn)| SessionInfo {
                id: *id,
                host: conn.host.id,
                state: conn.state.lock().unwrap().clone(),
                server_version: None,
                remote_os: None,
                connected_at: Some(conn.connected_at),
            })
            .collect()
    }

    async fn open_shell(&self, _session: SessionId, _pty: PtyRequest) -> KResult<ShellHandle> {
        unsupported()
    }

    async fn exec(&self, _session: SessionId, _req: ExecRequest) -> KResult<ExecOutput> {
        unsupported()
    }

    async fn exec_stream(
        &self,
        _session: SessionId,
        _command: String,
        _pty: bool,
    ) -> KResult<ExecStream> {
        unsupported()
    }

    async fn open_direct_tcpip(
        &self,
        session: SessionId,
        host: String,
        port: u16,
    ) -> KResult<ChannelIo> {
        let handle = self.0.handle(session)?;
        let channel = handle
            .channel_open_direct_tcpip(host, u32::from(port), "127.0.0.1", 0)
            .await
            .map_err(channel_error)?;
        Ok(Box::pin(channel.into_stream()))
    }

    async fn open_subsystem(&self, _session: SessionId, _name: &str) -> KResult<ChannelIo> {
        unsupported()
    }

    async fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        let conn = self.0.connection(session)?;
        let handle = self.0.handle(session)?;
        let granted = handle
            .tcpip_forward(bind_addr, u32::from(bind_port))
            .await
            .map_err(channel_error)?;
        let bound_port = if bind_port == 0 {
            u16::try_from(granted).map_err(|_| KError::Remote(format!("port {granted}")))?
        } else {
            bind_port
        };
        let (route, incoming) = mpsc::channel(FORWARD_BACKLOG);
        conn.routes.insert(bound_port, route);
        Ok(RemoteForwardListener {
            bound_port,
            incoming,
        })
    }

    async fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()> {
        let conn = self.0.connection(session)?;
        conn.routes.remove(bind_port);
        let handle = self.0.handle(session)?;
        handle
            .cancel_tcpip_forward(bind_addr, u32::from(bind_port))
            .await
            .map_err(channel_error)
    }
}
