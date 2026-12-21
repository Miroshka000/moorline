//! What the policy calls loopback is what the listener binds (docs/security/audit-r2.md,
//! "Forwards"). `ForwardKind::class` lets an agent open a local or SOCKS listener without a
//! question only on loopback; here every such address really ends up on loopback (a connection
//! to this machine's network address is refused), and an address the policy treats as reachable
//! is either refused by the manager or really reachable.

use moorline_api::agent::ToolClass;
use moorline_api::forward::{ForwardKind, ForwardManager, ForwardSpec, ForwardState};
use moorline_forward::{ForwardDeps, SshForwardManager};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids::WEB_1;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::time::Duration;
use tokio::net::TcpStream;

const ADDRESSES: &[&str] = &[
    "127.0.0.1",
    "127.0.0.2",
    "localhost",
    "LocalHost",
    "::1",
    "[::1]",
    "[127.0.0.1]",
    "",
    "*",
    "0.0.0.0",
    "::ffff:127.0.0.1",
    "127.1",
    "localhost.",
    " 127.0.0.1",
];
/// A connection to this machine takes milliseconds; Windows keeps retrying a refused one for
/// about two seconds, which counts as unreachable here.
const CONNECT: Duration = Duration::from_millis(500);

/// An address of this machine that other machines can reach, if it has one. Connecting a UDP
/// socket sends nothing; it only picks the interface a packet would leave by.
fn network_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

async fn reachable(at: SocketAddr) -> bool {
    matches!(
        tokio::time::timeout(CONNECT, TcpStream::connect(at)).await,
        Ok(Ok(_))
    )
}

fn local(bind_addr: &str) -> ForwardKind {
    ForwardKind::Local {
        bind_addr: bind_addr.to_owned(),
        bind_port: 0,
        target_host: "db".to_owned(),
        target_port: 5432,
    }
}

fn dynamic(bind_addr: &str) -> ForwardKind {
    ForwardKind::Dynamic {
        bind_addr: bind_addr.to_owned(),
        bind_port: 0,
    }
}

#[tokio::test]
async fn listeners_the_policy_calls_loopback_bind_loopback_only() {
    let Some(network) = network_address() else {
        eprintln!("no network address on this machine: nothing to reach from outside");
        return;
    };
    let core = FakeCore::builder().build();
    let manager = SshForwardManager::new(ForwardDeps {
        sessions: core.sessions.clone(),
        hosts: core.hosts.clone(),
        events: core.core.events.clone(),
    })
    .expect("inside a runtime");
    let mut reached_from_outside = 0;
    for addr in ADDRESSES {
        for kind in [local(addr), dynamic(addr)] {
            let class = kind.class();
            // Windows and macOS ask the user about a new program listening on every interface.
            if !cfg!(target_os = "linux") && class != ToolClass::Write {
                continue;
            }
            let spec = ForwardSpec {
                host: WEB_1,
                kind: kind.clone(),
                auto_start: false,
                label: None,
                created_by: Some("i5-security".to_owned()),
                expires_at: None,
            };
            let Ok(id) = manager.open(spec).await else {
                continue; // the manager refused the address: nothing listens
            };
            let info = manager.list().into_iter().find(|f| f.id == id);
            let Some(ForwardState::Listening { bound_port }) = info.map(|f| f.state) else {
                panic!("{kind:?} opened but does not listen");
            };
            let outside = reachable(SocketAddr::new(network, bound_port)).await;
            if class == ToolClass::Write {
                assert!(
                    !outside,
                    "{kind:?}: a loopback forward is reachable at {network}"
                );
            }
            reached_from_outside += usize::from(outside);
            manager.close(id).await.expect("close");
        }
    }
    assert!(
        !cfg!(target_os = "linux") || reached_from_outside > 0,
        "a listener on every interface is reachable at {network}: the check can see it"
    );
}
