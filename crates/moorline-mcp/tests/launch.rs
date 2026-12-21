//! With no app running, the bridge starts the one `app_path` names with `--headless-agent` and
//! waits for its endpoint; a window started later takes the endpoint over from that process, and
//! the bridge follows it. `app_path` names this very test binary, which plays the headless app
//! when started with `--headless-agent`, so the binary has its own `main` instead of the libtest
//! harness and reads the libtest flags it needs itself (see [`Selection`]).

mod common;

use common::*;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig, ServeEnd};
use moorline_mcp::{AgentToken, HEADLESS_AGENT_FLAG, write_app_path};
use moorline_testkit::FakeCore;
use rmcp::model::{
    CallToolRequestParams, CallToolResult, ClientCapabilities, ClientConfig, Implementation,
    ProtocolVersion,
};
use rmcp::service::RunningService;
use rmcp::{RoleClient, ServiceExt};
use serde_json::Value;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

const ENDPOINT_VARIABLE: &str = "MOORLINE_TEST_ENDPOINT";
const CONFIG_VARIABLE: &str = "MOORLINE_TEST_CONFIG_DIR";
const CLIENT_NAME: &str = "moorline-launch-test";
/// The pretend app never outlives a failed test by much.
const APP_LIFETIME: Duration = Duration::from_secs(60);

type TestFn = fn() -> Pin<Box<dyn Future<Output = ()>>>;

const TESTS: [(&str, TestFn); 2] = [
    ("the_bridge_starts_the_app_and_follows_a_takeover", || {
        Box::pin(the_bridge_starts_the_app_and_follows_a_takeover())
    }),
    ("the_started_app_does_not_hold_the_bridge_stdio", || {
        Box::pin(the_started_app_does_not_hold_the_bridge_stdio())
    }),
];

fn main() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == HEADLESS_AGENT_FLAG) {
        runtime.block_on(play_the_headless_app());
        return;
    }
    let selection = Selection::parse(&args);
    let chosen = TESTS.iter().filter(|(name, _)| selection.runs(name));
    if selection.list {
        for (name, _) in chosen {
            println!("{name}: test");
        }
        return;
    }
    let mut passed = 0;
    for (name, test) in chosen {
        runtime.block_on(test());
        println!("test {name} ... ok");
        passed += 1;
    }
    println!("\ntest result: ok. {passed} passed; 0 failed");
}

/// The libtest flags that pick tests (`--list`, `--ignored`, `--exact`, `--skip`, filters);
/// the rest (`--nocapture`, `--test-threads`, ...) mean nothing to two sequential tests.
#[derive(Default)]
struct Selection {
    list: bool,
    only_ignored: bool,
    exact: bool,
    filters: Vec<String>,
    skips: Vec<String>,
}

impl Selection {
    /// libtest options that take a value as the next argument.
    const WITH_VALUE: [&str; 7] = [
        "--format",
        "--test-threads",
        "--color",
        "--logfile",
        "--shuffle-seed",
        "--report-time",
        "-Z",
    ];

    fn parse(args: &[String]) -> Self {
        let mut selection = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--list" => selection.list = true,
                "--ignored" => selection.only_ignored = true,
                "--exact" => selection.exact = true,
                "--skip" => selection.skips.extend(args.next().cloned()),
                option if Self::WITH_VALUE.contains(&option) => {
                    args.next();
                }
                option if option.starts_with('-') => {}
                filter => selection.filters.push(filter.to_owned()),
            }
        }
        selection
    }

    /// None of these tests is ignored, so `--ignored` runs none of them.
    fn runs(&self, name: &str) -> bool {
        let matches = |pattern: &String| {
            if self.exact {
                name == pattern
            } else {
                name.contains(pattern.as_str())
            }
        };
        !self.only_ignored
            && (self.filters.is_empty() || self.filters.iter().any(matches))
            && !self.skips.iter().any(matches)
    }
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

/// The bridge on pipes, as an MCP client starts it, with `app_path` naming this binary.
async fn start_bridge(
    sandbox: &Sandbox,
    stderr: Stdio,
) -> (Child, RunningService<RoleClient, ClientConfig>) {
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
        .stderr(stderr)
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
    (process, client)
}

async fn the_bridge_starts_the_app_and_follows_a_takeover() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (mut process, client) = start_bridge(&sandbox, Stdio::inherit()).await;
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

/// A client that reads the bridge's stderr to the end must see the end when the bridge exits,
/// even though the app the bridge started keeps running (on Windows a child inherits every
/// inheritable handle, the bridge's pipes included, unless the bridge stops that).
async fn the_started_app_does_not_hold_the_bridge_stdio() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let (mut process, client) = start_bridge(&sandbox, Stdio::piped()).await;
    let mut stderr = process.stderr.take().unwrap();
    let read_to_end = tokio::spawn(async move {
        let mut text = Vec::new();
        stderr.read_to_end(&mut text).await.map(|_| text)
    });
    let started = client
        .call_tool(CallToolRequestParams::new("hosts_list"))
        .await
        .unwrap();
    assert_eq!(hosts(&started), 5, "the headless app answered: {started:?}");

    client.cancel().await.unwrap();
    let status = tokio::time::timeout(WAIT, process.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(status.success(), "{status}");
    let end = tokio::time::timeout(WAIT, read_to_end).await;

    // The pretend app is still serving: a window takes it over, and it exits.
    let window_core = FakeCore::builder().build();
    let window = IpcServer::bind(config(&sandbox, &token, false))
        .await
        .unwrap();
    Served::run(window, &window_core).shut_down().await;
    assert!(
        matches!(end, Ok(Ok(Ok(_)))),
        "stderr reached its end only when the app exited: {end:?}"
    );
}

fn hosts(result: &CallToolResult) -> usize {
    let text = result.content[0]
        .as_text()
        .map(|t| t.text.as_str())
        .unwrap();
    let hosts: Value = serde_json::from_str(text).unwrap();
    hosts.as_array().map(Vec::len).unwrap()
}
