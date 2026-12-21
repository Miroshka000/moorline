//! The `moorline-mcp` binary between an rmcp client and an `IpcServer` on the fake core: tools
//! come from the app's catalog in order, calls go through, an MCP cancel withdraws the pending
//! approval, and with no app the bridge still lists tools and says why calls fail. Both MCP
//! lifecycles are covered: `initialize` (sessions) and `server/discover` (2026-07-28).

mod common;

use common::bridge_process::*;
use common::scripted_app::ScriptedApp;
use common::*;
use moorline_api::agent::{ApprovalOutcome, ToolName, tool_catalog};
use moorline_testkit::{FakeCore, ScriptedApprover};
use rmcp::ClientLifecycleMode;
use serde_json::json;
use std::sync::Arc;

const CLIENT_NAME: &str = "moorline-test";

async fn tools_and_calls_reach_the_app(lifecycle: ClientLifecycleMode) {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let bridge = Bridge::start(&sandbox, lifecycle, CLIENT_NAME).await;

    let tools = bridge.client.list_all_tools().await.unwrap();
    let catalog = tool_catalog();
    assert_eq!(tools.len(), ToolName::ALL.len());
    for (tool, info) in tools.iter().zip(&catalog) {
        assert_eq!(tool.name, info.name.as_str());
        assert_eq!(tool.description.as_deref(), Some(info.description.as_str()));
        assert_eq!(tool.schema_as_json_value(), info.input_schema);
    }

    let hosts = bridge.call("hosts_list", json!({})).await;
    assert_eq!(hosts.is_error, Some(false));
    assert_eq!(text(&hosts).as_array().map(Vec::len), Some(5));
    let audit = core.core.audit.tail(1, None).await.unwrap();
    assert_eq!(
        audit[0].record.client, CLIENT_NAME,
        "the MCP client's name reaches the app"
    );

    let denied = bridge
        .call("exec", json!({"host": "db-1", "command": "touch /tmp/x"}))
        .await;
    assert_eq!(denied.is_error, Some(true));
    assert_eq!(text(&denied)["kind"], "policy_denied");
    bridge.stop().await;
    served.shut_down().await;
}

#[tokio::test]
async fn tools_and_calls_reach_the_app_over_initialize() {
    tools_and_calls_reach_the_app(sessions()).await;
}

#[tokio::test]
async fn tools_and_calls_reach_the_app_over_discover() {
    tools_and_calls_reach_the_app(stateless()).await;
}

#[tokio::test]
async fn an_mcp_cancel_withdraws_the_pending_approval() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let approver = Arc::new(ScriptedApprover::hanging());
    let core = FakeCore::builder().approver(approver.clone()).build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let bridge = Bridge::start(&sandbox, sessions(), CLIENT_NAME).await;

    let waiting = bridge.spawn_call("exec", json!({"host": "web-2", "command": "reboot"}));
    let asked = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    assert_eq!(asked[0].client, CLIENT_NAME);
    waiting.abort(); // rmcp sends notifications/cancelled for an abandoned request
    let withdrawn = approver.wait_withdrawn(asked[0].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));

    let after = bridge.call("hosts_list", json!({})).await;
    assert_eq!(
        after.is_error,
        Some(false),
        "the bridge keeps working after a cancel"
    );
    bridge.stop().await;
    served.shut_down().await;
}

#[tokio::test]
async fn without_an_app_tools_are_listed_and_calls_explain_why_they_fail() {
    let sandbox = Sandbox::new();
    sandbox.token().await;
    let bridge = Bridge::start(&sandbox, sessions(), CLIENT_NAME).await;
    let tools = bridge.client.list_all_tools().await.unwrap();
    assert_eq!(tools.len(), ToolName::ALL.len(), "the built-in catalog");
    let failed = bridge.call("hosts_list", json!({})).await;
    assert_eq!(failed.is_error, Some(true));
    let error = text(&failed);
    assert_eq!(error["kind"], "connection");
    assert!(
        error["message"].as_str().unwrap().contains("not running"),
        "{error}"
    );
    bridge.stop().await;
}

#[tokio::test]
async fn a_refusal_of_a_headless_app_says_nobody_saw_the_question() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let asking = json!({"host": "web-2", "command": "reboot"});
    for (headless, said) in [(true, "open the Moorline app"), (false, "denied by user")] {
        let served = Served::start(&sandbox, &token, &core, headless).await;
        let bridge = Bridge::start(&sandbox, sessions(), CLIENT_NAME).await;
        let refused = bridge.call("exec", asking.clone()).await;
        assert_eq!(refused.is_error, Some(true));
        let error = text(&refused);
        assert_eq!(error["kind"], "user_denied", "{error}");
        assert!(
            error["message"].as_str().unwrap().contains(said),
            "headless {headless}: {error}"
        );
        bridge.stop().await;
        served.shut_down().await;
    }
}

#[tokio::test]
async fn the_listed_tools_are_the_ones_the_app_sent() {
    let sandbox = Sandbox::new();
    sandbox.token().await;
    let mut catalog = tool_catalog();
    catalog.truncate(3);
    catalog[0].description = "said by the app, not built into the bridge".to_owned();
    let _app = ScriptedApp::listing(&sandbox.endpoint, catalog.clone());
    let bridge = Bridge::start(&sandbox, sessions(), CLIENT_NAME).await;

    let tools = bridge.client.list_all_tools().await.unwrap();
    let listed: Vec<_> = tools
        .iter()
        .map(|tool| {
            (
                tool.name.to_string(),
                tool.description.as_deref().map(str::to_owned),
            )
        })
        .collect();
    let sent: Vec<_> = catalog
        .iter()
        .map(|info| {
            (
                info.name.as_str().to_owned(),
                Some(info.description.clone()),
            )
        })
        .collect();
    assert_eq!(listed, sent);
    bridge.stop().await;
}
