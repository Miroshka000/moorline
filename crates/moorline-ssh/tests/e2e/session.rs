//! Sessions and channels: the conformance suite, shells, reconnects after clean and silent
//! drops, idle disconnect, disconnect during a connect, remote forwards, direct-tcpip,
//! subsystems, startup commands, the remote OS.

use crate::common::relay::Relay;
use crate::common::{Rig, STEP, test_options, trusting};
use async_trait::async_trait;
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::SessionId;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::model::Host;
use moorline_api::secret::Secret;
use moorline_api::ssh::{ConnectOptions, PtyRequest, SessionManager, ShellHandle, ShellInput};
use moorline_api::store::HostStore;
use moorline_ssh::SshOptions;
use moorline_testkit::conformance::{self, EventProbe, SessionFixture};
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT, Server, TestKey, USER};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn pty() -> PtyRequest {
    PtyRequest {
        term: "xterm-256color".into(),
        cols: 80,
        rows: 24,
        pixel_width: 0,
        pixel_height: 0,
        env: BTreeMap::new(),
    }
}

/// Shell output until it contains `needle`.
async fn read_until(shell: &mut ShellHandle, needle: &str) -> String {
    let mut seen = String::new();
    let read = tokio::time::timeout(STEP, async {
        while let Some(chunk) = shell.output.recv().await {
            seen.push_str(&String::from_utf8_lossy(&chunk));
            if seen.contains(needle) {
                return;
            }
        }
    });
    read.await
        .unwrap_or_else(|_| panic!("no {needle:?} in {seen:?}"));
    assert!(
        seen.contains(needle),
        "the shell ended before {needle:?}: {seen:?}"
    );
    seen
}

async fn type_line(shell: &ShellHandle, line: &str) {
    let data = ShellInput::Data(Bytes::from(format!("{line}\n")));
    shell.input.send(data).await.unwrap();
}

async fn expect_state(
    events: &mut EventProbe,
    id: SessionId,
    what: &str,
    wanted: fn(&SessionState) -> bool,
) {
    events
        .expect(what, |e| matches!(e, CoreEvent::SessionState { session, state, .. } if *session == id && wanted(state)))
        .await;
}

async fn key_host(rig: &Rig, server: Server) -> Host {
    let key = rig.key(TestKey::Ed25519).await;
    rig.host(server, USER, Some(key)).await
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_session_manager_conformance_suite_passes() {
    let rig = Rig::new();
    let host = key_host(&rig, Server::TargetA).await;
    let fixture = SessionFixture {
        manager: &*rig.ssh,
        events: &rig.fake.core.events,
        host: host.id,
    };
    conformance::session_manager(&fixture).await;
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn shells_resize_and_run_the_startup_command() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = rig.env.host(Server::TargetA, USER);
    host.identity = Some(key);
    host.startup_command = Some("echo p1-startup-$((6*7))".into());
    let host = rig.save(host, Server::TargetA).await;
    let lease = rig.connect(host.id).await;
    let mut shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    read_until(&mut shell, "p1-startup-42").await;
    type_line(&shell, "stty size").await;
    read_until(&mut shell, "24 80").await;
    let resize = ShellInput::Resize {
        cols: 100,
        rows: 30,
        pixel_width: 0,
        pixel_height: 0,
    };
    shell.input.send(resize).await.unwrap();
    type_line(&shell, "stty size").await;
    read_until(&mut shell, "30 100").await;
    type_line(&shell, "exit 5").await;
    assert_eq!(
        tokio::time::timeout(STEP, shell.exit)
            .await
            .unwrap()
            .unwrap(),
        Some(5)
    );
}

/// A host reached through `relay`, which stands for the network.
async fn relayed_host(rig: &Rig, relay: &Relay, keepalive_secs: Option<u32>) -> Host {
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = rig.env.host(Server::TargetA, USER);
    // The relay listens on loopback wherever the testenv itself is.
    host.address = "127.0.0.1".to_owned();
    host.port = relay.port;
    host.identity = Some(key);
    host.keepalive_secs = keepalive_secs;
    rig.save(host, Server::TargetA).await
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_dropped_connection_comes_back_under_the_same_session_id() {
    let rig = Rig::new();
    let relay = Relay::start(&rig.env.host, rig.env.port(Server::TargetA)).await;
    let host = relayed_host(&rig, &relay, None).await;
    let lease = rig.connect(host.id).await;
    let shell = rig.ssh.open_shell(lease.id, pty()).await.unwrap();
    let mut events = rig.events();
    relay.cut();
    expect_state(&mut events, lease.id, "Reconnecting", |s| {
        matches!(s, SessionState::Reconnecting { .. })
    })
    .await;
    expect_state(&mut events, lease.id, "Connected again", |s| {
        *s == SessionState::Connected
    })
    .await;
    let listed = rig
        .ssh
        .sessions()
        .into_iter()
        .find(|s| s.id == lease.id)
        .unwrap();
    assert_eq!(listed.state, SessionState::Connected);
    assert_eq!(rig.run(lease.id, "echo back").await.stdout, "back\n");
    let exit = tokio::time::timeout(STEP, shell.exit).await.unwrap();
    assert_eq!(
        exit.unwrap(),
        None,
        "a shell of the lost connection ends without a code"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_silent_drop_is_noticed_after_about_two_and_a_half_keepalives() {
    let rig = Rig::new();
    let relay = Relay::start(&rig.env.host, rig.env.port(Server::TargetA)).await;
    let host = relayed_host(&rig, &relay, Some(1)).await;
    let lease = rig.connect(host.id).await;
    let mut events = rig.events();
    let silent_at = Instant::now();
    relay.silence();
    expect_state(&mut events, lease.id, "Reconnecting", |s| {
        matches!(s, SessionState::Reconnecting { .. })
    })
    .await;
    let noticed = silent_at.elapsed();
    assert!(
        noticed >= Duration::from_millis(1500) && noticed <= Duration::from_secs(6),
        "{noticed:?}"
    );
    expect_state(&mut events, lease.id, "Connected again", |s| {
        *s == SessionState::Connected
    })
    .await;
    assert_eq!(rig.run(lease.id, "echo back").await.stdout, "back\n");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn an_unheld_session_ends_after_the_idle_time_but_open_channels_hold_it() {
    let options = SshOptions {
        idle_disconnect: Duration::from_secs(1),
        ..test_options()
    };
    let rig = Rig::with(trusting(), options);
    let host = key_host(&rig, Server::TargetA).await;
    let lease = rig.connect(host.id).await;
    let id = lease.id;
    let stream = rig
        .ssh
        .exec_stream(id, "sleep 3".into(), false)
        .await
        .unwrap();
    let mut events = rig.events();
    drop(lease);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(
        rig.ssh.sessions().iter().any(|s| s.id == id),
        "the open stream holds the session"
    );
    tokio::time::timeout(STEP, stream.exit)
        .await
        .unwrap()
        .unwrap();
    drop(stream.stdin);
    drop((stream.stdout, stream.stderr, stream.process));
    let ended = events
        .expect("idle Disconnected", |e| {
            matches!(e, CoreEvent::SessionState { session, state: SessionState::Disconnected { .. }, .. } if *session == id)
        })
        .await;
    assert!(
        matches!(ended, CoreEvent::SessionState { state: SessionState::Disconnected { reason: Some(r) }, .. } if r == "idle")
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn remote_forwards_bring_connections_back() {
    let rig = Rig::new();
    let host = key_host(&rig, Server::TargetB).await;
    let lease = rig.connect(host.id).await;
    let mut listener = rig
        .ssh
        .request_remote_forward(lease.id, "127.0.0.1".into(), 0)
        .await
        .unwrap();
    let port = listener.bound_port;
    let command = format!("printf p1-hello | nc -N -w 5 127.0.0.1 {port}");
    let client = rig.run(lease.id, &command);
    let server = async {
        let mut incoming = tokio::time::timeout(STEP, listener.incoming.recv())
            .await
            .unwrap()
            .unwrap();
        let mut hello = Vec::new();
        incoming.io.read_to_end(&mut hello).await.unwrap();
        incoming.io.write_all(b"p1-world").await.unwrap();
        incoming.io.shutdown().await.unwrap();
        hello
    };
    let (out, hello) = tokio::join!(client, server);
    assert_eq!(hello, b"p1-hello");
    assert_eq!(out.stdout, "p1-world");
    rig.ssh
        .cancel_remote_forward(lease.id, "127.0.0.1".into(), port)
        .await
        .unwrap();
    let again = rig
        .ssh
        .cancel_remote_forward(lease.id, "127.0.0.1".into(), port)
        .await;
    assert!(matches!(again, Err(KError::NotFound(_))));
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn direct_tcpip_and_sftp_channels_open() {
    let rig = Rig::new();
    let host = key_host(&rig, Server::TargetA).await;
    let lease = rig.connect(host.id).await;
    let mut web = rig
        .ssh
        .open_direct_tcpip(lease.id, NGINX_HOST.into(), NGINX_PORT)
        .await
        .unwrap();
    web.write_all(b"GET / HTTP/1.0\r\nHost: nginx\r\n\r\n")
        .await
        .unwrap();
    let mut page = String::new();
    tokio::time::timeout(STEP, web.read_to_string(&mut page))
        .await
        .unwrap()
        .unwrap();
    assert!(page.contains(NGINX_MARKER), "{page}");

    let mut sftp = rig.ssh.open_subsystem(lease.id, "sftp").await.unwrap();
    // SSH_FXP_INIT, version 3; the answer is SSH_FXP_VERSION (2).
    sftp.write_all(&[0, 0, 0, 5, 1, 0, 0, 0, 3]).await.unwrap();
    let mut head = [0u8; 5];
    tokio::time::timeout(STEP, sftp.read_exact(&mut head))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(head[4], 2, "{head:?}");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_remote_os_comes_from_the_banner_then_from_the_first_command() {
    let rig = Rig::new();
    let host = key_host(&rig, Server::TargetA).await;
    let lease = rig.connect(host.id).await;
    let info = || {
        let sessions = rig.ssh.sessions();
        sessions.into_iter().find(|s| s.id == lease.id).unwrap()
    };
    let before = info();
    let banner = before.server_version.unwrap_or_default();
    assert!(banner.starts_with("SSH-2.0-OpenSSH_"), "{banner}");
    assert_eq!(before.remote_os.as_deref(), Some("Debian"), "{banner}");
    rig.run(lease.id, "true").await;
    let after = info().remote_os.unwrap_or_default();
    assert!(after.starts_with("Debian GNU/Linux"), "{after}");
}

/// Never answers a host key question, like a user who walked away.
struct WalkedAway;

#[async_trait]
impl Interaction for WalkedAway {
    async fn confirm_host_key(&self, _: HostKeyQuestion) -> HostKeyDecision {
        std::future::pending().await
    }

    async fn prompt(&self, _: PromptQuestion) -> Option<Vec<Secret>> {
        None
    }

    async fn confirm_agent_signature(&self, _: AgentSignQuestion) -> AgentSignDecision {
        AgentSignDecision::Deny
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn disconnect_stops_a_connect_waiting_for_the_user() {
    let rig = Rig::with(Arc::new(WalkedAway), test_options());
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = rig.env.host(Server::TargetB, USER);
    host.identity = Some(key);
    rig.fake.hosts.upsert_host(host.clone()).await.unwrap();
    let mut events = rig.events();
    let ssh = Arc::clone(&rig.ssh);
    let connecting = tokio::spawn(async move {
        let opts = ConnectOptions::default();
        ssh.connect(host.id, opts).await.map(|lease| lease.id)
    });
    let event = events
        .expect("Connecting", |e| {
            matches!(
                e,
                CoreEvent::SessionState {
                    state: SessionState::Connecting { .. },
                    ..
                }
            )
        })
        .await;
    let CoreEvent::SessionState { session, .. } = event else {
        unreachable!()
    };
    // The host key question is open now; the user closes the tab instead.
    tokio::time::sleep(Duration::from_millis(500)).await;
    rig.ssh.disconnect(session).await.unwrap();
    let ended = tokio::time::timeout(STEP, connecting)
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(ended, Err(KError::Disconnected)), "{ended:?}");
    assert!(rig.ssh.sessions().is_empty());
}
