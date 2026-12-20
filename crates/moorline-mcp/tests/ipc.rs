//! The IPC server around the fake `AgentService`: authentication, routing, concurrency, cancel,
//! the tool catalog and token rotation, through `IpcClient` and through raw frames.

mod common;

use common::*;
use moorline_api::KError;
use moorline_api::agent::{ApprovalOutcome, tool_catalog};
use moorline_api::ipc::MAX_FRAME_BYTES;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::IpcClient;
use moorline_testkit::{FakeCore, ScriptedApprover};
use serde_json::json;
use std::sync::Arc;

/// `exec` on `web-2` (agent mode Ask) waits for the approver.
fn asking_exec() -> serde_json::Value {
    json!({"host": "web-2", "command": "reboot"})
}

fn hanging_core() -> (FakeCore, Arc<ScriptedApprover>) {
    let approver = Arc::new(ScriptedApprover::hanging());
    let core = FakeCore::builder().approver(approver.clone()).build();
    (core, approver)
}

#[tokio::test]
async fn only_the_right_token_gets_in() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let wrong = AgentToken::generate();
    let refused = IpcClient::connect(&sandbox.endpoint, &wrong, &identity("t")).await;
    assert!(matches!(refused, Err(KError::AuthFailed(_))), "{refused:?}");
    let client = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    assert_eq!(client.app().app_version, "window");
    assert!(!client.app().headless);
    served.shut_down().await;
}

#[tokio::test]
async fn hello_must_come_first_and_speak_this_protocol() {
    let sandbox = Sandbox::new();
    let (token, text) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;

    let mut early = Raw::connect(&sandbox.endpoint).await;
    early.send(&json!({"type": "list_tools", "id": 1})).await;
    assert_eq!(early.recv().await, None, "closed without an answer");

    let mut old = Raw::connect(&sandbox.endpoint).await;
    let mut hello = hello(&text);
    hello["protocol"] = json!(1);
    old.send(&hello).await;
    let refused = old.recv().await.unwrap();
    assert_eq!(refused["type"], "hello_err");
    assert!(refused["message"].as_str().unwrap().contains("protocol 1"));
    assert_eq!(old.recv().await, None);
    served.shut_down().await;
}

#[tokio::test]
async fn the_catalog_is_the_apps_tool_catalog_in_order() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let client = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    let listed = client.list_tools().await.unwrap();
    let expected = tool_catalog();
    assert_eq!(listed.len(), 25);
    for (got, want) in listed.iter().zip(&expected) {
        assert_eq!(got.name, want.name.as_str());
        assert_eq!(got.description, want.description);
        assert_eq!(got.input_schema, want.input_schema);
    }
    served.shut_down().await;
}

#[tokio::test]
async fn calls_run_in_parallel_and_cancel_withdraws_the_approval() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (core, approver) = hanging_core();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let client = IpcClient::connect(&sandbox.endpoint, &token, &identity("claude-code"))
        .await
        .unwrap();

    let waiting = {
        let client = client.clone();
        tokio::spawn(async move { client.call("exec", asking_exec()).await })
    };
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    assert_eq!(asked[0].client, "claude-code");
    let hosts = client.call("hosts_list", json!({})).await.unwrap();
    assert_eq!(
        hosts.as_array().map(Vec::len),
        Some(5),
        "answered while the exec waits"
    );

    waiting.abort();
    let withdrawn = approver.wait_withdrawn(asked[0].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));
    assert!(
        !client.is_closed(),
        "withdrawn by Cancel, not by closing the connection"
    );
    assert!(client.call("hosts_list", json!({})).await.is_ok());
    served.shut_down().await;
}

#[tokio::test]
async fn a_bridge_that_leaves_has_its_calls_cancelled() {
    let sandbox = Sandbox::new();
    let (token, text) = sandbox.token().await;
    let (core, approver) = hanging_core();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let mut raw = Raw::connect(&sandbox.endpoint).await;
    raw.send(&hello(&text)).await;
    assert_eq!(raw.recv().await.unwrap()["type"], "hello_ok");
    raw.send(&json!({"type": "request", "id": 1, "method": "exec", "params": asking_exec()}))
        .await;
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    drop(raw);
    let withdrawn = approver.wait_withdrawn(asked[0].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));
    served.shut_down().await;
}

#[tokio::test]
async fn every_request_gets_exactly_one_answer_with_its_id() {
    let sandbox = Sandbox::new();
    let (token, text) = sandbox.token().await;
    let (core, approver) = hanging_core();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let mut raw = Raw::connect(&sandbox.endpoint).await;
    raw.send(&hello(&text)).await;
    raw.recv().await.unwrap();

    raw.send(&json!({"type": "request", "id": 1, "method": "rm_rf", "params": {}}))
        .await;
    let unknown = raw.recv().await.unwrap();
    assert_eq!(
        (
            unknown["id"].clone(),
            unknown["outcome"]["err"]["kind"].clone()
        ),
        (json!(1), json!("invalid"))
    );

    raw.send(&json!({"type": "request", "id": 2, "method": "exec", "params": {"host": 1}}))
        .await;
    let malformed = raw.recv().await.unwrap();
    assert_eq!(malformed["id"], 2);
    assert!(
        malformed["outcome"]["err"]["detail"]
            .as_str()
            .unwrap()
            .starts_with("exec:")
    );

    raw.send(&json!({"type": "request", "id": 3, "method": "exec", "params": asking_exec()}))
        .await;
    approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    raw.send(&json!({"type": "request", "id": 3, "method": "hosts_list", "params": {}}))
        .await;
    let duplicate = raw.recv().await.unwrap();
    assert_eq!(
        (
            duplicate["id"].clone(),
            duplicate["outcome"]["err"]["kind"].clone()
        ),
        (json!(3), json!("invalid"))
    );

    raw.send(&json!({"type": "cancel", "id": 3})).await;
    let cancelled = raw.recv().await.unwrap();
    assert_eq!(
        (
            cancelled["id"].clone(),
            cancelled["outcome"]["err"]["kind"].clone()
        ),
        (json!(3), json!("cancelled"))
    );
    raw.send(&json!({"type": "cancel", "id": 3})).await;
    raw.send(&json!({"type": "list_tools", "id": 4})).await;
    assert_eq!(
        raw.recv().await.unwrap()["id"],
        4,
        "a second cancel is not answered"
    );
    served.shut_down().await;
}

#[tokio::test]
async fn an_oversized_frame_closes_the_connection() {
    let sandbox = Sandbox::new();
    let (token, text) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let mut raw = Raw::connect(&sandbox.endpoint).await;
    raw.send(&hello(&text)).await;
    raw.recv().await.unwrap();
    raw.send_line(&"x".repeat(MAX_FRAME_BYTES + 1)).await;
    assert_eq!(raw.recv().await, None);
    served.shut_down().await;
}

#[tokio::test]
async fn a_rotated_token_disconnects_old_bridges() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (core, approver) = hanging_core();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let old = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    let waiting = {
        let old = old.clone();
        tokio::spawn(async move { old.call("exec", asking_exec()).await })
    };
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");

    let rotated = AgentToken::rotate(sandbox.config_dir()).await.unwrap();
    served.control.set_token(rotated.clone());
    tokio::time::timeout(WAIT, old.closed())
        .await
        .expect("the old bridge is dropped");
    assert!(matches!(waiting.await.unwrap(), Err(KError::Disconnected)));
    assert_eq!(
        approver.wait_withdrawn(asked[0].id, WAIT).await,
        Some(ApprovalOutcome::Cancelled)
    );
    let refused = IpcClient::connect(&sandbox.endpoint, &token, &identity("t")).await;
    assert!(matches!(refused, Err(KError::AuthFailed(_))), "{refused:?}");
    IpcClient::connect(&sandbox.endpoint, &rotated, &identity("t"))
        .await
        .unwrap();
    served.shut_down().await;
}

#[tokio::test]
async fn shutting_down_cancels_running_calls_and_releases_the_endpoint() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (core, approver) = hanging_core();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let client = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    let waiting = {
        let client = client.clone();
        tokio::spawn(async move { client.call("exec", asking_exec()).await })
    };
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    served.shut_down().await;
    assert_eq!(
        approver.wait_withdrawn(asked[0].id, WAIT).await,
        Some(ApprovalOutcome::Cancelled)
    );
    assert!(matches!(waiting.await.unwrap(), Err(KError::Disconnected)));
    let again = Served::start(&sandbox, &token, &core, false).await;
    again.shut_down().await;
}
