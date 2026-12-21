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
    let approver = Arc::new(ScriptedApprover::hanging());
    let core = FakeCore::builder().approver(approver.clone()).build();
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
    // Both calls are running once both wait for an answer.
    let asked = approver.wait_for_requests(2, WAIT).await;
    assert!(asked.is_some(), "two calls run");
    let third = tokio::time::timeout(WAIT, client.call("exec", hanging))
        .await
        .expect("the third call is refused, not left waiting");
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

#[tokio::test]
async fn a_window_does_not_wait_for_a_holder_that_never_answers() {
    let dir = tempfile::tempdir().unwrap();
    let endpoint = private_endpoint(&dir);
    let mut silent = transport::Listener::bind(&endpoint).unwrap();
    let holder = tokio::spawn(async move {
        let mut kept = Vec::new();
        while let Ok(stream) = silent.accept().await {
            kept.push(stream);
        }
    });
    let window = IpcServer::bind(IpcServerConfig {
        endpoint: endpoint.clone(),
        token: AgentToken::generate(),
        app_version: "unit".to_owned(),
        headless: false,
    });
    // Well under the 150 s a headless holder gets to drain its calls.
    let bound = tokio::time::timeout(Duration::from_secs(40), window)
        .await
        .expect("refused without waiting out the takeover");
    let Err(error) = bound else {
        panic!("bound an endpoint someone else holds");
    };
    assert!(matches!(error, KError::Conflict(_)), "{error:?}");
    holder.abort();
}
