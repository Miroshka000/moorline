//! With no app running, the bridge starts the one `app_path` names with `--headless-agent` and
//! waits for its endpoint; a window started later takes the endpoint over from that process, and
//! the bridge follows it. `app_path` names this very test binary, which plays the headless app
//! when started with `--headless-agent` (so it runs without the test harness).

mod common;

use common::*;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig, ServeEnd};
use moorline_mcp::{AgentToken, HEADLESS_AGENT_FLAG, write_app_path};
use moorline_testkit::FakeCore;
use rmcp::ServiceExt;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    ProtocolVersion,
};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;

const ENDPOINT_VARIABLE: &str = "MOORLINE_TEST_ENDPOINT";
const CONFIG_VARIABLE: &str = "MOORLINE_TEST_CONFIG_DIR";
const CLIENT_NAME: &str = "moorline-launch-test";
/// The pretend app never outlives a failed test by much.
const APP_LIFETIME: Duration = Duration::from_secs(60);

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    if std::env::args().any(|arg| arg == HEADLESS_AGENT_FLAG) {
        runtime.block_on(play_the_headless_app());
        return;
    }
    runtime.block_on(the_bridge_starts_the_app_and_follows_a_takeover());
    println!("test the_bridge_starts_the_app_and_follows_a_takeover ... ok");
}

async fn play_the_headless_app() {
    let endpoint = IpcEndpoint::at(std::env::var_os(ENDPOINT_VARIABLE).unwrap());
    let config_dir = PathBuf::from(std::env::var_os(CONFIG_VARIABLE).unwrap());
    let server = IpcServer::bind(IpcServerConfig {
        endpoint,
        token: AgentToken::load_or_create(&config_dir).await.unwrap(),
        app_version: "pretend-headless".to_owned(),
        headless: true,
    })
    .await
    .unwrap();
    let core = FakeCore::builder().build();
    let served = tokio::time::timeout(APP_LIFETIME, server.serve(Arc::clone(&core.core.agent)));
    assert_eq!(served.await.ok(), Some(ServeEnd::HandedOver));
}

async fn the_bridge_starts_the_app_and_follows_a_takeover() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let me = std::env::current_exe().unwrap();
    write_app_path(sandbox.config_dir(), &me).await.unwrap();
    let mut process = Command::new(env!("CARGO_BIN_EXE_moorline-mcp"))
        .arg("--config-dir")
        .arg(sandbox.config_dir())
        .arg("--endpoint")
        .arg(sandbox.endpoint.as_os_str())
        .env(ENDPOINT_VARIABLE, sandbox.endpoint.as_os_str())
        .env(CONFIG_VARIABLE, sandbox.config_dir())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let transport = (
        process.stdout.take().unwrap(),
        process.stdin.take().unwrap(),
    );
    let client = ClientConfig::new(
        ClientCapabilities::default(),
        Implementation::new(CLIENT_NAME, "1.0"),
    )
    .with_protocol_version(ProtocolVersion::LATEST_WITH_INITIALIZE)
    .serve(transport)
    .await
    .unwrap();
    let hosts_list = || client.call_tool(CallToolRequestParams::new("hosts_list"));

    let started = hosts_list().await.unwrap();
    assert_eq!(hosts(&started), 5, "the headless app answered: {started:?}");

    let window_core = FakeCore::builder().build();
    let window = IpcServer::bind(config(&sandbox, &token, false))
        .await
        .unwrap();
    let window = Served::run(window, &window_core);
    let followed = hosts_list().await.unwrap();
    assert_eq!(hosts(&followed), 5);
    let last = window_core.core.audit.tail(1, None).await.unwrap();
    assert_eq!(
        (last[0].record.tool.as_str(), last[0].record.client.as_str()),
        ("hosts_list", CLIENT_NAME),
        "the call went to the window"
    );

    client.cancel().await.unwrap();
    let status = tokio::time::timeout(WAIT, process.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success(), "{status}");
    window.shut_down().await;
}

fn hosts(result: &CallToolResult) -> usize {
    let text = result.content[0]
        .as_text()
        .map(|t| t.text.as_str())
        .unwrap();
    let hosts: Value = serde_json::from_str(text).unwrap();
    hosts.as_array().map(Vec::len).unwrap()
}
