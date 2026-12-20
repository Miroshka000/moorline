use super::recording::RecordingSessions;
use crate::{ForwardDeps, SshForwardManager};
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId, SessionId};
use moorline_api::ssh::SessionManager;
use moorline_testkit::FakeCore;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::fixtures::ids::WEB_1;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// How long a test waits for something that should happen at once.
pub(super) const WAIT: Duration = Duration::from_secs(10);

/// A forward manager on the fake core; every channel of the fake session manager echoes.
pub(super) struct Harness {
    pub(super) core: FakeCore,
    pub(super) sessions: Arc<RecordingSessions>,
    pub(super) manager: SshForwardManager,
}

impl Harness {
    pub(super) fn new() -> Self {
        Self::on(FakeCore::builder().build())
    }

    pub(super) fn on(core: FakeCore) -> Self {
        let sessions = Arc::new(RecordingSessions::new(core.sessions.clone()));
        let deps = ForwardDeps {
            sessions: sessions.clone(),
            hosts: core.hosts.clone(),
            events: core.core.events.clone(),
        };
        let manager = SshForwardManager::new(deps).expect("tests run inside a runtime");
        Self {
            core,
            sessions,
            manager,
        }
    }

    pub(super) fn probe(&self) -> EventProbe {
        EventProbe::new(&self.core.core.events)
    }

    /// Opens `kind` on `web-1`; returns the id and the port it listens on.
    pub(super) async fn open(&self, kind: ForwardKind) -> (ForwardId, u16) {
        let id = self.manager.open(spec(WEB_1, kind)).await.unwrap();
        (id, self.port(id))
    }

    pub(super) fn info(&self, id: ForwardId) -> Option<ForwardInfo> {
        self.manager.list().into_iter().find(|info| info.id == id)
    }

    /// The port forward `id` listens on now.
    pub(super) fn port(&self, id: ForwardId) -> u16 {
        match self.info(id).map(|info| info.state) {
            Some(ForwardState::Listening { bound_port }) => bound_port,
            other => panic!("forward {id} is not listening: {other:?}"),
        }
    }

    /// The live session the fake keeps for `host`.
    pub(super) fn session_of(&self, host: HostId) -> SessionId {
        self.core
            .sessions
            .sessions()
            .into_iter()
            .find(|info| info.host == host)
            .map(|info| info.id)
            .expect("the host has a session")
    }
}

pub(super) fn spec(host: HostId, kind: ForwardKind) -> ForwardSpec {
    ForwardSpec {
        host,
        kind,
        auto_start: false,
        label: Some("test".into()),
        created_by: None,
        expires_at: None,
    }
}

/// `-L 127.0.0.1:0:host:port`.
pub(super) fn local(host: &str, port: u16) -> ForwardKind {
    ForwardKind::Local {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
        target_host: host.into(),
        target_port: port,
    }
}

/// `-D 127.0.0.1:0`.
pub(super) fn dynamic() -> ForwardKind {
    ForwardKind::Dynamic {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
    }
}

/// `-R 127.0.0.1:0:127.0.0.1:port`.
pub(super) fn remote(port: u16) -> ForwardKind {
    ForwardKind::Remote {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
        target_host: "127.0.0.1".into(),
        target_port: port,
    }
}

/// A TCP echo server on this machine; returns its port.
pub(super) async fn echo_server() -> u16 {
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

pub(super) async fn connect(port: u16) -> TcpStream {
    tokio::time::timeout(WAIT, TcpStream::connect(("127.0.0.1", port)))
        .await
        .expect("connect in time")
        .expect("the forward accepts")
}

/// Writes `payload` and expects it back.
pub(super) async fn roundtrip<S>(stream: &mut S, payload: &[u8])
where
    S: AsyncReadExt + AsyncWriteExt + Unpin,
{
    stream.write_all(payload).await.unwrap();
    let mut echoed = vec![0; payload.len()];
    tokio::time::timeout(WAIT, stream.read_exact(&mut echoed))
        .await
        .expect("echo in time")
        .expect("echo");
    assert_eq!(echoed, payload);
}

/// The other side closed or reset the connection.
pub(super) async fn expect_closed<S: AsyncReadExt + Unpin>(stream: &mut S) {
    let mut buf = [0u8; 16];
    let read = tokio::time::timeout(WAIT, stream.read(&mut buf))
        .await
        .expect("the connection is cut in time");
    assert!(
        matches!(read, Ok(0) | Err(_)),
        "the connection is still open: {read:?}"
    );
}

/// Nothing listens on `port` (any more: a listener being dropped right now may still take a
/// connection, so this tries until `WAIT`).
pub(super) async fn expect_refused(port: u16) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while let Ok(Ok(_accepted)) =
        tokio::time::timeout(WAIT, TcpStream::connect(("127.0.0.1", port))).await
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "port {port} still accepts connections"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Polls `check` until it holds.
pub(super) async fn eventually(what: &str, check: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !check() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{what}: not within {WAIT:?}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}
