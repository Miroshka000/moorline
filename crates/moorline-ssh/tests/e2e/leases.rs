//! Who gets which session: `reuse` never hands out a transfer's own connection, and a remote
//! forward whose listener is dropped gives its port back.

use crate::common::{Rig, STEP};
use moorline_api::ssh::{ConnectOptions, SessionManager};
use moorline_testkit::env::{Server, TestKey, USER};
use std::time::Duration;

fn reuse() -> ConnectOptions {
    ConnectOptions {
        reuse: true,
        timeout: Some(STEP),
        initiator: None,
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_reusing_connect_never_gets_a_dedicated_session() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let host = rig.host(Server::TargetA, USER, Some(key)).await;
    let dedicated = rig.connect(host.id).await;
    let shared = rig.ssh.connect(host.id, reuse()).await.unwrap();
    assert_ne!(
        shared.id, dedicated.id,
        "the transfer's own session was shared"
    );
    let again = rig.ssh.connect(host.id, reuse()).await.unwrap();
    assert_eq!(again.id, shared.id, "reusing connects share one session");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_dropped_remote_forward_listener_gives_its_port_back() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let host = rig.host(Server::TargetB, USER, Some(key)).await;
    let lease = rig.connect(host.id).await;
    let listener = rig
        .ssh
        .request_remote_forward(lease.id, "127.0.0.1".into(), 0)
        .await
        .unwrap();
    let port = listener.bound_port;
    drop(listener);
    // The route goes and the server stops listening, so the same port can be asked for again.
    let started = tokio::time::Instant::now();
    loop {
        let again = rig
            .ssh
            .request_remote_forward(lease.id, "127.0.0.1".into(), port)
            .await;
        match again {
            Ok(listener) => {
                assert_eq!(listener.bound_port, port);
                break;
            }
            Err(error) => assert!(
                started.elapsed() < STEP,
                "port {port} is still forwarded: {error}"
            ),
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
