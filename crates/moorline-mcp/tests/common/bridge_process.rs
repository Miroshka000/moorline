//! The `moorline-mcp` binary under an rmcp client, the way Claude Desktop and Claude Code run it:
//! a child process speaking MCP on stdin/stdout.

use super::{Sandbox, WAIT};
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    ProtocolVersion,
};
use rmcp::service::RunningService;
use rmcp::{ClientLifecycleMode, ClientServiceExt, RoleClient};
use serde_json::Value;
use std::process::Stdio;
use tokio::process::{Child, Command};
use tokio::task::JoinHandle;

pub struct Bridge {
    pub process: Child,
    pub client: RunningService<RoleClient, ClientConfig>,
}

impl Bridge {
    /// Starts the bridge for the app at `sandbox` (it never starts an app itself); the MCP client
    /// introduces itself as `client_name`.
    pub async fn start(
        sandbox: &Sandbox,
        lifecycle: ClientLifecycleMode,
        client_name: &str,
    ) -> Self {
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
            Implementation::new(client_name, "1.0"),
        )
        .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE);
        let client = handler
            .serve_with_lifecycle((stdout, stdin), lifecycle)
            .await
            .unwrap();
        Self { process, client }
    }

    pub async fn call(&self, tool: &'static str, arguments: Value) -> CallToolResult {
        self.client
            .call_tool(request(tool, arguments))
            .await
            .unwrap()
    }

    /// A call running in a task. Aborting the task is how a client gives up on a call: rmcp
    /// sends `notifications/cancelled` for it.
    pub fn spawn_call(&self, tool: &'static str, arguments: Value) -> JoinHandle<CallToolResult> {
        let peer = self.client.peer().clone();
        let request = request(tool, arguments);
        tokio::spawn(async move { peer.call_tool(request).await.unwrap() })
    }

    /// Closing stdin ends the bridge, as when Claude quits.
    pub async fn stop(mut self) {
        self.client.cancel().await.unwrap();
        let status = tokio::time::timeout(WAIT, self.process.wait())
            .await
            .unwrap()
            .unwrap();
        assert!(status.success(), "{status}");
    }
}

fn request(tool: &'static str, arguments: Value) -> CallToolRequestParams {
    let Value::Object(arguments) = arguments else {
        panic!("arguments are an object");
    };
    CallToolRequestParams::new(tool).with_arguments(arguments)
}

/// MCP sessions that start with `initialize`.
pub fn sessions() -> ClientLifecycleMode {
    ClientLifecycleMode::Initialize
}

/// The stateless lifecycle of MCP 2026-07-28 (`server/discover`).
pub fn stateless() -> ClientLifecycleMode {
    ClientLifecycleMode::Discover {
        preferred_versions: vec![ProtocolVersion::V_2026_07_28],
    }
}

/// The JSON text of a tool result (a value, or `{kind, detail, message}` for an error).
pub fn text(result: &CallToolResult) -> Value {
    let text = result.content[0]
        .as_text()
        .map(|t| t.text.as_str())
        .unwrap();
    serde_json::from_str(text).unwrap()
}
