//! The e2e bed: a forward manager on real SSH sessions to the testenv servers, hosts in a fake
//! store, one event bus. Helpers for TCP clients and a local echo server.

mod client;
mod ssh;

pub use ssh::TestSsh;

use moorline_api::event::{CoreEvent, EVENT_BUS_CAPACITY, SessionState};
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId, SessionId};
use moorline_api::ssh::{ConnectOptions, SessionLease, SessionManager};
use moorline_api::store::HostStore;
use moorline_forward::{ForwardDeps, SshForwardManager};
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use moorline_testkit::fixtures::Fixtures;
use moorline_testkit::{FAKE_MASTER_PASSWORD, FakeHostStore, VaultGate};
use russh::keys::decode_secret_key;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;

/// How long the servers may take to answer at all.
const READY: Duration = Duration::from_secs(120);
/// How long a step that should be quick may take over SSH.
pub const WAIT: Duration = Duration::from_secs(20);

pub struct Testbed {
    pub events: broadcast::Sender<CoreEvent>,
    pub hosts: Arc<FakeHostStore>,
    pub ssh: Arc<TestSsh>,
    pub manager: SshForwardManager,
    pub target_a: HostId,
    pub target_b: HostId,
}

impl Testbed {
    pub async fn new() -> Self {
        let env = TestEnv::from_env();
        env.wait_ready(READY).await.expect("the testenv answers");
        let (events, _) = broadcast::channel(EVENT_BUS_CAPACITY);
        let gate = VaultGate::unlocked(FAKE_MASTER_PASSWORD);
        let hosts = Arc::new(FakeHostStore::new(gate, events.clone(), &Fixtures::empty()));
        let (target_a, target_b) = (
            env.host(Server::TargetA, USER),
            env.host(Server::TargetB, USER),
        );
        let ids = (target_a.id, target_b.id);
        for host in [target_a, target_b] {
            hosts.upsert_host(host).await.unwrap();
        }
        let key_text = env.private_key(TestKey::Ed25519).unwrap();
        let key = Arc::new(decode_secret_key(&key_text, None).unwrap());
        let ssh = Arc::new(TestSsh::new(env, hosts.clone(), events.clone(), key));
        let deps = ForwardDeps {
            sessions: ssh.clone(),
            hosts: hosts.clone(),
            events: events.clone(),
        };
        let manager = SshForwardManager::new(deps).unwrap();
        Self {
            events,
            hosts,
            ssh,
            manager,
            target_a: ids.0,
            target_b: ids.1,
        }
    }

    pub fn probe(&self) -> EventProbe {
        EventProbe::new(&self.events)
    }

    /// Opens `kind` on `host`; returns the id and the port it listens on.
    pub async fn open(&self, host: HostId, kind: ForwardKind) -> (ForwardId, u16) {
        let id = self.manager.open(spec(host, kind)).await.unwrap();
        (id, self.port(id))
    }

    pub fn info(&self, id: ForwardId) -> Option<ForwardInfo> {
        self.manager.list().into_iter().find(|info| info.id == id)
    }

    pub fn port(&self, id: ForwardId) -> u16 {
        match self.info(id).map(|info| info.state) {
            Some(ForwardState::Listening { bound_port }) => bound_port,
            other => panic!("forward {id} is not listening: {other:?}"),
        }
    }

    /// A connection of its own to `host`, not shared with the forwards: a client on the server.
    pub async fn second_session(&self, host: HostId) -> SessionLease {
        self.ssh
            .connect(host, ConnectOptions::default())
            .await
            .unwrap()
    }

    /// The session the forwards to `host` share.
    pub fn shared_session(&self, host: HostId) -> SessionId {
        self.ssh
            .sessions()
            .into_iter()
            .find(|info| info.host == host)
            .map(|info| info.id)
            .expect("a session to the host")
    }

    /// A lease on the session the forwards to `host` share: while it lives the session does not
    /// end by idling, so only the forward itself can cut its connections.
    pub async fn keep_shared_session(&self, host: HostId) -> SessionLease {
        let shared = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = self.ssh.connect(host, shared).await.unwrap();
        assert_eq!(
            lease.id,
            self.shared_session(host),
            "the forward's own session"
        );
        lease
    }

    /// The session is still up: the cut came from the forward, not from the session ending.
    pub fn assert_session_up(&self, lease: &SessionLease) {
        let state = self
            .ssh
            .sessions()
            .into_iter()
            .find(|info| info.id == lease.id)
            .map(|info| info.state);
        assert_eq!(state, Some(SessionState::Connected));
    }

    pub async fn save(&self, id: ForwardId, spec: ForwardSpec) {
        self.hosts.upsert_forward(id, spec).await.unwrap();
    }
}

pub fn spec(host: HostId, kind: ForwardKind) -> ForwardSpec {
    ForwardSpec {
        host,
        kind,
        auto_start: false,
        label: Some("p3-e2e".into()),
        created_by: None,
        expires_at: None,
    }
}

/// `-L 127.0.0.1:0:host:port`.
pub fn local(host: &str, port: u16) -> ForwardKind {
    ForwardKind::Local {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
        target_host: host.into(),
        target_port: port,
    }
}

/// `-D 127.0.0.1:0`.
pub fn dynamic() -> ForwardKind {
    ForwardKind::Dynamic {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
    }
}

/// `-R 127.0.0.1:0:127.0.0.1:port` (the server picks its port).
pub fn remote(port: u16) -> ForwardKind {
    ForwardKind::Remote {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
        target_host: "127.0.0.1".into(),
        target_port: port,
    }
}

/// A TCP echo server on this machine; returns its port.
pub async fn echo_server() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (mut reader, mut writer) = stream.split();
                let _echoed = tokio::io::copy(&mut reader, &mut writer).await;
            });
        }
    });
    port
}

pub async fn connect(port: u16) -> TcpStream {
    tokio::time::timeout(WAIT, TcpStream::connect(("127.0.0.1", port)))
        .await
        .expect("connect in time")
        .expect("the forward accepts")
}

/// `GET /` through a forward that leads to `host:80`; returns the whole response.
pub async fn http_get(port: u16, host: &str) -> String {
    let mut stream = connect(port).await;
    let request = format!("GET / HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut response = Vec::new();
    tokio::time::timeout(WAIT, stream.read_to_end(&mut response))
        .await
        .expect("the page in time")
        .expect("the page");
    String::from_utf8_lossy(&response).into_owned()
}

/// Writes `payload` and expects it back.
pub async fn roundtrip<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, payload: &[u8]) {
    stream.write_all(payload).await.unwrap();
    let mut echoed = vec![0; payload.len()];
    tokio::time::timeout(WAIT, stream.read_exact(&mut echoed))
        .await
        .expect("echo in time")
        .expect("echo");
    assert_eq!(echoed, payload);
}

/// The first line the other side sends (an SSH server's banner).
pub async fn first_line<S: AsyncRead + Unpin>(stream: &mut S) -> String {
    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    tokio::time::timeout(WAIT, reader.read_line(&mut line))
        .await
        .expect("a line in time")
        .expect("a line");
    line.trim_end().to_owned()
}

/// The other side closed or reset the connection.
pub async fn expect_closed<S: AsyncRead + Unpin>(stream: &mut S) {
    let mut buf = [0u8; 256];
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let read = tokio::time::timeout_at(deadline, stream.read(&mut buf))
            .await
            .expect("the connection is cut in time");
        if matches!(read, Ok(0) | Err(_)) {
            return;
        }
    }
}

/// Nothing listens on `port` any more (a listener being dropped right now may still take a
/// connection, so this tries for a while).
pub async fn expect_refused(port: u16) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while let Ok(Ok(_accepted)) =
        tokio::time::timeout(WAIT, TcpStream::connect(("127.0.0.1", port))).await
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "port {port} still accepts connections"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Polls `check` until it holds.
pub async fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !check() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{what}: not within {WAIT:?}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Matches the `ForwardState` event of `id` that `wanted` accepts.
pub fn state_of(
    id: ForwardId,
    wanted: impl Fn(&ForwardState) -> bool,
) -> impl Fn(&CoreEvent) -> bool {
    move |event| matches!(event, CoreEvent::ForwardState { forward, state } if *forward == id && wanted(state))
}
