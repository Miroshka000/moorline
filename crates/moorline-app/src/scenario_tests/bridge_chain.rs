//! I3: Claude Code's chain into the real app window (run after I1 + I2 are merged). The
//! `moorline-mcp` binary (MOORLINE_MCP_BIN) under a raw MCP client named `claude-code` → the IPC
//! server serving this window's agent on the real backends → testenv. Questions land in the
//! window's approval feed (ApprovalBroker → ApprovalFeed), one is left to time out, one is
//! allowed with a click.

use super::real_app::{RealApp, open_real_app, settle_real};
use super::real_servers::{MASTER, add_the_host, open_its_terminal};
use super::*;
use moorline_api::model::AuditOutcome;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig};
use moorline_testkit::env::{ACTIVE_UNIT, TestEnv};
use serde_json::{Value, json};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const APPROVAL_TIMEOUT_SECS: u32 = 3;

/// The `moorline-mcp` binary: `MOORLINE_MCP_BIN`, else the one `cargo test --workspace` builds
/// in the target folder this test runs from (`target/<profile>/moorline-mcp`).
pub(super) fn mcp_bin() -> std::path::PathBuf {
    if let Some(bin) = std::env::var_os("MOORLINE_MCP_BIN") {
        return bin.into();
    }
    let name = format!("moorline-mcp{}", std::env::consts::EXE_SUFFIX);
    let test_exe = std::env::current_exe().expect("test executable");
    test_exe
        .ancestors()
        .map(|dir| dir.join(&name))
        .find(|bin| bin.is_file())
        .expect("build moorline-mcp or set MOORLINE_MCP_BIN")
}

struct RawBridge {
    _process: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    next_id: u64,
}

impl RawBridge {
    async fn start(config_dir: &std::path::Path, endpoint: &IpcEndpoint) -> Self {
        let mut process = Command::new(mcp_bin())
            .arg("--config-dir")
            .arg(config_dir)
            .arg("--endpoint")
            .arg(endpoint.as_os_str())
            .arg("--no-launch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true)
            .spawn()
            .expect("the bridge starts");
        let stdin = process.stdin.take().expect("stdin");
        let lines = BufReader::new(process.stdout.take().expect("stdout")).lines();
        let mut bridge = Self {
            _process: process,
            stdin,
            lines,
            next_id: 1,
        };
        let hello = bridge
            .request(
                "initialize",
                json!({
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": {"name": "claude-code", "version": "2.0.0"}
                }),
            )
            .await;
        assert_eq!(hello["result"]["serverInfo"]["name"], "moorline", "{hello}");
        bridge
            .send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await;
        bridge
    }

    async fn send(&mut self, message: Value) {
        let mut line = message.to_string();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).await.expect("write");
        self.stdin.flush().await.expect("flush");
    }

    async fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        loop {
            let line = self.lines.next_line().await.expect("read").expect("a line");
            let message: Value = serde_json::from_str(&line).expect("json");
            if message["id"] == id {
                return message;
            }
        }
    }

    /// tools/call: (is_error, the JSON text of its content).
    async fn call(&mut self, tool: &str, arguments: Value) -> (bool, Value) {
        let answer = self
            .request("tools/call", json!({"name": tool, "arguments": arguments}))
            .await;
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        let body = serde_json::from_str(text).unwrap_or(Value::String(text.to_owned()));
        (result["isError"] == true, body)
    }
}

type Shared = Arc<tokio::sync::Mutex<RawBridge>>;

fn call(
    app: &RealApp,
    bridge: &Shared,
    tool: &'static str,
    args: Value,
) -> JoinHandle<(bool, Value)> {
    let bridge = bridge.clone();
    app.runtime
        .spawn(async move { bridge.lock().await.call(tool, args).await })
}

fn finish(
    app: &RealApp,
    cx: &mut VisualTestContext,
    task: JoinHandle<(bool, Value)>,
) -> (bool, Value) {
    assert!(settle_real(cx, |_| task.is_finished()), "the call ends");
    app.runtime.block_on(task).expect("the call task")
}

#[gpui::test]
#[ignore = "needs testenv"]
fn claude_code_through_the_bridge_into_the_window(cx: &mut TestAppContext) {
    let env = TestEnv::from_env();
    let (app, cx) = open_real_app(cx);
    let _entered = app.runtime.enter();
    create_vault(&app.shell, MASTER, cx);
    let label = format!("i3-target-a-{}", std::process::id());
    let host = add_the_host(&app, &env, &label, cx);
    open_its_terminal(&app, &label, cx);

    let store = app.core.hosts.clone();
    let mut asking = host.clone();
    asking.agent_mode = AgentMode::Ask;
    app.runtime.block_on(async move {
        store.upsert_host(asking).await.expect("Ask mode");
        let mut settings = store.agent_settings().await.expect("settings");
        settings.approval_timeout_secs = APPROVAL_TIMEOUT_SECS;
        store.set_agent_settings(settings).await.expect("timeout");
    });

    let sandbox = tempfile::tempdir().expect("sandbox");
    let endpoint = IpcEndpoint::at(format!(r"\\.\pipe\i3-app-{:016x}", rand_suffix()));
    let agent = app.core.agent.clone();
    let (config_dir, served_endpoint) = (sandbox.path().to_owned(), endpoint.clone());
    let server_control = app.runtime.block_on(async move {
        let server = IpcServer::bind(IpcServerConfig {
            endpoint: served_endpoint,
            token: AgentToken::load_or_create(&config_dir)
                .await
                .expect("token"),
            app_version: "i3-scratch".to_owned(),
            headless: false,
        })
        .await
        .expect("bind");
        let control = server.control();
        tokio::spawn(server.serve(agent));
        control
    });
    let bridge: Shared = Arc::new(tokio::sync::Mutex::new(
        app.runtime
            .block_on(RawBridge::start(sandbox.path(), &endpoint)),
    ));

    let tools = app.runtime.block_on({
        let bridge = bridge.clone();
        async move { bridge.lock().await.request("tools/list", json!({})).await }
    });
    assert_eq!(tools["result"]["tools"].as_array().map(Vec::len), Some(25));

    let (failed, status) = finish(
        &app,
        cx,
        call(&app, &bridge, "host_status", json!({"host": label})),
    );
    assert!(!failed, "{status}");
    eprintln!("host_status: {status}");
    let (failed, logs) = finish(
        &app,
        cx,
        call(
            &app,
            &bridge,
            "logs",
            json!({"host": label, "source": {"source": "journal", "unit": ACTIVE_UNIT}, "lines": 5}),
        ),
    );
    eprintln!("logs: failed={failed} {logs}");

    let feed = cx.read(|cx| app.shell.read(cx).feed().clone());
    // Left alone: the card shows, then the timeout takes it away and the model hears why.
    let ignored = call(
        &app,
        &bridge,
        "exec",
        json!({"host": label, "command": "printf i3-ignored"}),
    );
    assert!(
        settle_real(cx, |cx| pending(&feed, cx) == 1),
        "the question shows in the feed"
    );
    let shown = cx.read(|cx| feed.read(cx).pending());
    assert_eq!(shown[0].client, "claude-code");
    assert!(
        shown[0].detail.contains("printf i3-ignored"),
        "{:?}",
        shown[0].detail
    );
    assert_eq!(shown[0].hosts[0].label, label);
    assert!(
        cx.debug_bounds("approval-allow-0").is_some(),
        "the card is drawn"
    );
    let (failed, error) = finish(&app, cx, ignored);
    assert!(failed);
    assert_eq!(error["kind"], "approval_timeout", "{error}");
    assert!(
        settle_real(cx, |cx| pending(&feed, cx) == 0),
        "the card is withdrawn"
    );
    assert!(
        settle_real(cx, |cx| cx.debug_bounds("approval-allow-0").is_none()),
        "the card is gone"
    );

    // Answered: "Allow" runs it.
    let allowed = call(
        &app,
        &bridge,
        "exec",
        json!({"host": label, "command": "printf i3-allowed"}),
    );
    assert!(
        settle_real(cx, |cx| pending(&feed, cx) == 1),
        "the second question shows"
    );
    assert!(
        click_after_reading(cx, "approval-allow-0"),
        "\"allow\" is drawn"
    );
    let (failed, output) = finish(&app, cx, allowed);
    assert!(!failed, "{output}");
    assert_eq!(output["stdout"], "i3-allowed", "{output}");

    let audit = app.core.audit.clone();
    let records = app
        .runtime
        .block_on(async move { audit.tail(100, None).await.expect("audit") });
    let outcomes: Vec<(String, String, AuditOutcome)> = records
        .into_iter()
        .map(|entry| entry.record)
        .filter(|r| r.tool != "host_mode" && r.tool != "agent_settings")
        .map(|r| (r.client, r.tool, r.outcome))
        .collect();
    eprintln!("audit: {outcomes:?}");
    assert!(
        outcomes
            .iter()
            .all(|(client, _, _)| client == "claude-code")
    );
    assert!(
        outcomes
            .iter()
            .any(|(_, _, outcome)| *outcome == AuditOutcome::ApprovalTimedOut)
    );
    server_control.shutdown();
}

fn rand_suffix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0)
        ^ u64::from(std::process::id())
}
