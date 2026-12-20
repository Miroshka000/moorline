//! The `moorline-mcp` binary between an rmcp client and an `IpcServer` on the fake core: tools
//! come from the app's catalog in order, calls go through, an MCP cancel withdraws the pending
//! approval, and with no app the bridge still lists tools and says why calls fail. Both MCP
//! lifecycles are covered: `initialize` (sessions) and `server/discover` (2026-07-28).

mod common;

use common::*;
use moorline_api::agent::{ApprovalOutcome, ToolName, tool_catalog};
use moorline_testkit::{FakeCore, ScriptedApprover};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    ProtocolVersion,
};
use rmcp::service::RunningService;
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient};
use serde_json::{Value, json};
use std::process::Stdio;
use std::sync::Arc;
use tokio::process::{Child, Command};

const CLIENT_NAME: &str = "moorline-test";

struct Bridge {
    process: Child,
    client: RunningService<RoleClient, ClientConfig>,
}

impl Bridge {
    async fn start(sandbox: &Sandbox, lifecycle: ClientLifecycleMode) -> Self {
        let mut process = Command::new(env!("CARGO_BIN_EXE_moorline-mcp"))
            .arg("--config-dir")
            .arg(sandbox.config_dir())
            .arg("--endpoint")
            .arg(sandbox.endpoint.as_os_str())
            .arg("--no-launch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let stdout = process.stdout.take().unwrap();
        let stdin = process.stdin.take().unwrap();
        let handler = ClientConfig::new(
            ClientCapabilities::default(),
            Implementation::new(CLIENT_NAME, "1.0"),
        )
        .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE);
        let client = handler
            .serve_with_lifecycle((stdout, stdin), lifecycle)
            .await
            .unwrap();
        Self { process, client }
    }

    async fn call(&self, tool: &'static str, arguments: Value) -> CallToolResult {
        let Value::Object(arguments) = arguments else {
            panic!("arguments are an object");
        };
        let request = CallToolRequestParams::new(tool).with_arguments(arguments);
        self.client.call_tool(request).await.unwrap()
    }

    /// Closing stdin ends the bridge, as when Claude quits.
    async fn stop(mut self) {
        self.client.cancel().await.unwrap();
        let status = tokio::time::timeout(WAIT, self.process.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(status.success(), "{status}");
    }
}

fn sessions() -> ClientLifecycleMode {
    ClientLifecycleMode::Initialize
}

fn stateless() -> ClientLifecycleMode {
    ClientLifecycleMode::Discover {
        preferred_versions: vec![ProtocolVersion::V_2026_07_28],
    }
}

fn text(result: &CallToolResult) -> Value {
    let text = result.content[0]
        .as_text()
        .map(|t| t.text.as_str())
        .unwrap();
    serde_json::from_str(text).unwrap()
}

async fn tools_and_calls_reach_the_app(lifecycle: ClientLifecycleMode) {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let bridge = Bridge::start(&sandbox, lifecycle).await;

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
    let bridge = Bridge::start(&sandbox, sessions()).await;

    let peer = bridge.client.peer().clone();
    let waiting = tokio::spawn(async move {
        let Value::Object(arguments) = json!({"host": "web-2", "command": "reboot"}) else {
            unreachable!()
        };
        peer.call_tool(CallToolRequestParams::new("exec").with_arguments(arguments))
            .await
    });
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
    let bridge = Bridge::start(&sandbox, sessions()).await;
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
