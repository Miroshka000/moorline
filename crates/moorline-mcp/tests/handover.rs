//! A starting GUI takes the endpoint over from a headless instance: calls in flight finish,
//! new calls are refused without running, then the endpoint is released. A window is never
//! taken over, and a headless instance never takes over.

mod common;

use common::*;
use moorline_api::KError;
use moorline_api::agent::{ApprovalDecision, ApprovalOutcome};
use moorline_mcp::ipc::{IpcClient, IpcServer, ServeEnd};
use moorline_testkit::{ApprovalStep, FakeCore, ScriptedApprover};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

/// A headless core whose approvals take a while: a call stays in flight during the handover.
fn slow_core() -> (FakeCore, Arc<ScriptedApprover>) {
    let slow = ApprovalStep::After(Duration::from_millis(700), ApprovalDecision::AllowOnce);
    let approver = Arc::new(ScriptedApprover::new(slow));
    let core = FakeCore::builder().approver(approver.clone()).build();
    (core, approver)
}

#[tokio::test]
async fn a_handover_finishes_calls_in_flight_refuses_new_ones_then_releases() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (core, approver) = slow_core();
    let headless = Served::start(&sandbox, &token, &core, true).await;
    let bridge = IpcClient::connect(&sandbox.endpoint, &token, &identity("claude-code"))
        .await
        .unwrap();
    assert!(bridge.app().headless);
    let in_flight = {
        let bridge = bridge.clone();
        tokio::spawn(async move {
            bridge
                .call("exec", json!({"host": "web-2", "command": "echo deployed"}))
                .await
        })
    };
    approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call is in flight");

    let gui = IpcClient::connect(&sandbox.endpoint, &token, &identity("moorline-app"))
        .await
        .unwrap();
    assert_eq!(gui.handover().await.unwrap(), 1);
    let refused = bridge.call("hosts_list", json!({})).await;
    assert!(
        matches!(refused, Err(KError::Connection(ref m)) if m.contains("switching")),
        "{refused:?}"
    );
    let finished = in_flight.await.unwrap().unwrap();
    assert_eq!(
        finished["stdout"], "deployed\n",
        "the call in flight ran to its end"
    );

    tokio::time::timeout(WAIT, gui.closed())
        .await
        .expect("connections close after the drain");
    let end = tokio::time::timeout(WAIT, headless.task)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(end, ServeEnd::HandedOver);
    let window = Served::start(&sandbox, &token, &core, false).await;
    window.shut_down().await;
}

#[tokio::test]
async fn a_starting_window_takes_over_by_itself() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (core, approver) = slow_core();
    let headless = Served::start(&sandbox, &token, &core, true).await;
    let bridge = IpcClient::connect(&sandbox.endpoint, &token, &identity("claude-code"))
        .await
        .unwrap();
    let in_flight = {
        let bridge = bridge.clone();
        tokio::spawn(async move {
            bridge
                .call("exec", json!({"host": "web-2", "command": "echo deployed"}))
                .await
        })
    };
    approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call is in flight");

    let server = IpcServer::bind(config(&sandbox, &token, false))
        .await
        .unwrap();
    let finished = in_flight.await.unwrap().unwrap();
    assert_eq!(
        finished["stdout"], "deployed\n",
        "bind waited for the call in flight"
    );
    assert_eq!(headless.task.await.unwrap(), ServeEnd::HandedOver);
    assert!(bridge.is_closed());
    let window = Served::run(server, &core);
    let after = IpcClient::connect(&sandbox.endpoint, &token, &identity("claude-code"))
        .await
        .unwrap();
    assert!(!after.app().headless);
    window.shut_down().await;
}

#[tokio::test]
async fn a_window_is_never_taken_over() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let window = Served::start(&sandbox, &token, &core, false).await;
    let second = IpcServer::bind(config(&sandbox, &token, false)).await;
    assert!(
        matches!(second, Err(KError::Conflict(_))),
        "{:?}",
        second.err()
    );
    let headless = IpcServer::bind(config(&sandbox, &token, true)).await;
    assert!(
        matches!(headless, Err(KError::Conflict(_))),
        "{:?}",
        headless.err()
    );
    let asked = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    assert!(matches!(asked.handover().await, Err(KError::Disconnected)));
    let still = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    assert_eq!(still.list_tools().await.unwrap().len(), 25);
    window.shut_down().await;
}

#[tokio::test]
async fn a_headless_instance_does_not_take_over_another() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let first = Served::start(&sandbox, &token, &core, true).await;
    let second = IpcServer::bind(config(&sandbox, &token, true)).await;
    assert!(
        matches!(second, Err(KError::Conflict(_))),
        "{:?}",
        second.err()
    );
    first.shut_down().await;
}

#[tokio::test]
async fn calls_cancelled_during_a_handover_are_withdrawn() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let approver = Arc::new(ScriptedApprover::hanging());
    let core = FakeCore::builder().approver(approver.clone()).build();
    let headless = Served::start(&sandbox, &token, &core, true).await;
    let bridge = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    let waiting = {
        let bridge = bridge.clone();
        tokio::spawn(async move {
            bridge
                .call("exec", json!({"host": "web-2", "command": "reboot"}))
                .await
        })
    };
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    let gui = IpcClient::connect(&sandbox.endpoint, &token, &identity("moorline-app"))
        .await
        .unwrap();
    assert_eq!(gui.handover().await.unwrap(), 1);
    waiting.abort();
    assert_eq!(
        approver.wait_withdrawn(asked[0].id, WAIT).await,
        Some(ApprovalOutcome::Cancelled)
    );
    tokio::time::timeout(WAIT, gui.closed())
        .await
        .expect("the drain ends with the cancel");
    assert_eq!(headless.task.await.unwrap(), ServeEnd::HandedOver);
}
