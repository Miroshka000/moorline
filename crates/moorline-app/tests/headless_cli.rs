//! The `moorline` binary started the way the bridge starts it: `--headless-agent`, no window.
//! It serves the agent socket (the bridge sees 25 tools) until a window takes it over, then
//! exits. Fake builds only: they keep their files in a scratch folder and listen on an endpoint
//! of their own, never on a real installation's.
#![cfg(feature = "fake")]

use moorline_app::bridge::bridge_endpoint;
use moorline_app::launch::app_dirs;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{ClientIdentity, IpcClient};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// Longest a headless start, or its exit after the handover, may take on a loaded machine.
const LIMIT: Duration = Duration::from_secs(60);
/// Tools of the agent surface (ARCHITECTURE §5).
const TOOLS: usize = 25;

/// Kills the child if the test fails before it exits.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _already_gone = self.0.kill();
    }
}

#[test]
fn headless_agent_serves_the_bridge_until_a_window_takes_over() {
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let child = Command::new(env!("CARGO_BIN_EXE_moorline"))
        .arg("--headless-agent")
        .env("RUST_LOG", "info")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary starts");
    let mut running = Running(child);
    let client = runtime.block_on(connect());
    let tools = runtime
        .block_on(client.list_tools())
        .expect("the catalog comes from the headless app");
    assert_eq!(tools.len(), TOOLS);
    assert!(client.app().headless, "the bridge sees a headless app");
    runtime
        .block_on(client.handover())
        .expect("the headless app accepts the handover");
    let started = Instant::now();
    let status = loop {
        if let Some(status) = running.0.try_wait().expect("the child can be waited for") {
            break status;
        }
        assert!(
            started.elapsed() < LIMIT,
            "the headless app exits after a handover"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    if let Some(mut pipe) = running.0.stderr.take() {
        let _partial = std::io::Read::read_to_string(&mut pipe, &mut stderr);
    }
    assert!(status.success(), "{stderr}");
    assert!(
        stderr.contains("headless: the vault stays locked"),
        "{stderr}"
    );
    assert!(stderr.contains("took the bridge over"), "{stderr}");
    let token = std::fs::read_to_string(token_path()).unwrap_or_default();
    assert_eq!(token.trim().len(), 64, "a hex token exists for the bridge");
    assert!(!stderr.contains(token.trim()), "the token is never logged");
}

/// Connects as the bridge does, retrying until the headless app listens.
async fn connect() -> IpcClient {
    let endpoint = bridge_endpoint().expect("the fake endpoint");
    let identity = ClientIdentity {
        name: "headless-test".to_owned(),
        version: "1".to_owned(),
    };
    let started = Instant::now();
    loop {
        let token = AgentToken::load(&config_dir()).await;
        if let Ok(token) = token
            && let Ok(client) = IpcClient::connect(&endpoint, &token, &identity).await
        {
            return client;
        }
        assert!(started.elapsed() < LIMIT, "the headless app listens");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn config_dir() -> std::path::PathBuf {
    app_dirs().expect("the fake folders").config_dir
}

fn token_path() -> std::path::PathBuf {
    config_dir().join(moorline_api::paths::TOKEN_FILE_NAME)
}
