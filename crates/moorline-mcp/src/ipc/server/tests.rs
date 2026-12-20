//! Server limits, which need crate internals to shrink. The protocol itself is tested through
//! the public API in `tests/`.

use super::*;
use crate::AgentToken;
use crate::ipc::{ClientIdentity, IpcClient, IpcEndpoint, transport};
use moorline_api::KError;
use moorline_testkit::{FakeCore, ScriptedApprover};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;

const WAIT: Duration = Duration::from_secs(5);

fn private_endpoint(dir: &tempfile::TempDir) -> IpcEndpoint {
    if cfg!(windows) {
        IpcEndpoint::at(format!(
            r"\\.\pipe\moorline-unit-{:016x}",
            rand::random::<u64>()
        ))
    } else {
        IpcEndpoint::at(dir.path().join("agent.sock"))
    }
}

async fn serve_with(
    limits: ServerLimits,
    core: &FakeCore,
    endpoint: &IpcEndpoint,
    token: &AgentToken,
) -> ServerControl {
    let server = IpcServer::bind(IpcServerConfig {
        endpoint: endpoint.clone(),
        token: token.clone(),
        app_version: "unit".to_owned(),
        headless: false,
    })
    .await
    .unwrap()
    .with_limits(limits);
    let control = server.control();
    tokio::spawn(server.serve(Arc::clone(&core.core.agent)));
    control
}

fn identity() -> ClientIdentity {
    ClientIdentity {
        name: "unit".to_owned(),
        version: "1".to_owned(),
    }
}

#[tokio::test]
async fn a_connection_that_never_says_hello_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = private_endpoint(&dir);
    let core = FakeCore::builder().build();
    let limits = ServerLimits {
        hello_timeout: Duration::from_millis(200),
        ..ServerLimits::default()
    };
    let control = serve_with(limits, &core, &endpoint, &AgentToken::generate()).await;
    let mut silent = transport::connect(&endpoint).await.unwrap();
    let mut buffer = [0u8; 64];
    let read = tokio::time::timeout(WAIT, silent.read(&mut buffer))
        .await
        .unwrap();
    assert!(
        matches!(read, Ok(0) | Err(_)),
        "closed without an answer: {read:?}"
    );
    control.shutdown();
}

#[tokio::test]
async fn calls_and_connections_are_bounded() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = private_endpoint(&dir);
    let core = FakeCore::builder()
        .approver(Arc::new(ScriptedApprover::hanging()))
        .build();
    let token = AgentToken::generate();
    let limits = ServerLimits {
        calls_per_connection: 2,
        connections: 1,
        ..ServerLimits::default()
    };
    let control = serve_with(limits, &core, &endpoint, &token).await;
    let client = IpcClient::connect(&endpoint, &token, &identity())
        .await
        .unwrap();
    let hanging = json!({"host": "web-2", "command": "reboot"});
    let calls: Vec<_> = (0..2)
        .map(|_| {
            let client = client.clone();
            let params = hanging.clone();
            tokio::spawn(async move { client.call("exec", params).await })
        })
        .collect();
    tokio::time::sleep(Duration::from_millis(200)).await;
    let third = client.call("exec", hanging).await;
    assert!(
        matches!(third, Err(KError::Invalid(ref m)) if m.contains("more than 2")),
        "{third:?}"
    );
    let second = IpcClient::connect(&endpoint, &token, &identity()).await;
    assert!(second.is_err(), "one connection at a time: {second:?}");
    for call in calls {
        call.abort();
    }
    control.shutdown();
}
