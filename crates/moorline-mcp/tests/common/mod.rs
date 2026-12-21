//! Shared by the integration tests: a private endpoint per test, a token whose text the test
//! knows, a server on the fake core (or any agent), the bridge binary under an MCP client, and
//! raw NDJSON conversations for protocol edge cases.
#![allow(dead_code)] // each test binary uses its own subset

pub mod bridge_process;
pub mod scripted_app;

use moorline_api::agent::AgentService;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{
    ClientIdentity, IpcEndpoint, IpcServer, IpcServerConfig, ServeEnd, ServerControl,
};
use moorline_testkit::FakeCore;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines, ReadHalf, WriteHalf};
use tokio::task::JoinHandle;

pub const WAIT: Duration = Duration::from_secs(10);

/// A private place for one test: config dir (token, app_path) and an endpoint nobody else uses.
pub struct Sandbox {
    pub dir: tempfile::TempDir,
    pub endpoint: IpcEndpoint,
}

impl Sandbox {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let endpoint = if cfg!(windows) {
            IpcEndpoint::at(format!(
                r"\\.\pipe\moorline-test-{:016x}",
                rand::random::<u64>()
            ))
        } else {
            IpcEndpoint::at(dir.path().join("run").join("agent.sock"))
        };
        Self { dir, endpoint }
    }

    pub fn config_dir(&self) -> &Path {
        self.dir.path()
    }

    /// The token file, written here with known text.
    pub async fn token(&self) -> (AgentToken, String) {
        let text = format!("{:032x}", rand::random::<u128>());
        std::fs::write(self.config_dir().join("agent.token"), &text).unwrap();
        (AgentToken::load(self.config_dir()).await.unwrap(), text)
    }
}

/// A server serving in a task, the fake core's agent unless said otherwise.
pub struct Served {
    pub control: ServerControl,
    pub task: JoinHandle<ServeEnd>,
}

impl Served {
    pub async fn start(
        sandbox: &Sandbox,
        token: &AgentToken,
        core: &FakeCore,
        headless: bool,
    ) -> Self {
        let server = IpcServer::bind(config(sandbox, token, headless))
            .await
            .unwrap();
        Self::run(server, core)
    }

    pub fn run(server: IpcServer, core: &FakeCore) -> Self {
        Self::serve(server, Arc::clone(&core.core.agent))
    }

    pub fn serve(server: IpcServer, agent: Arc<dyn AgentService>) -> Self {
        let control = server.control();
        let task = tokio::spawn(server.serve(agent));
        Self { control, task }
    }

    pub async fn shut_down(self) {
        self.control.shutdown();
        let end = tokio::time::timeout(WAIT, self.task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(end, ServeEnd::ShutDown);
    }
}

pub fn config(sandbox: &Sandbox, token: &AgentToken, headless: bool) -> IpcServerConfig {
    IpcServerConfig {
        endpoint: sandbox.endpoint.clone(),
        token: token.clone(),
        app_version: if headless { "headless" } else { "window" }.to_owned(),
        headless,
    }
}

pub fn identity(name: &str) -> ClientIdentity {
    ClientIdentity {
        name: name.to_owned(),
        version: "test".to_owned(),
    }
}

/// `Hello` as a bridge sends it.
pub fn hello(token: &str) -> Value {
    json!({"type": "hello", "protocol": 2, "token": token, "client": "raw", "bridge_version": "0"})
}

#[cfg(unix)]
pub type RawStream = tokio::net::UnixStream;
#[cfg(windows)]
pub type RawStream = tokio::net::windows::named_pipe::NamedPipeClient;

/// An NDJSON conversation with no client logic in between.
pub struct Raw {
    lines: Lines<BufReader<ReadHalf<RawStream>>>,
    write: WriteHalf<RawStream>,
}

impl Raw {
    pub async fn connect(endpoint: &IpcEndpoint) -> Self {
        #[cfg(unix)]
        let stream = tokio::net::UnixStream::connect(Path::new(endpoint.as_os_str()))
            .await
            .unwrap();
        #[cfg(windows)]
        let stream = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(endpoint.as_os_str())
            .unwrap();
        let (read, write) = tokio::io::split(stream);
        Self {
            lines: BufReader::new(read).lines(),
            write,
        }
    }

    pub async fn send(&mut self, frame: &Value) {
        self.send_line(&frame.to_string()).await;
    }

    pub async fn send_line(&mut self, line: &str) {
        // A server that already closed refuses the write; `recv` then reports the close.
        let _closed = self.write.write_all(format!("{line}\n").as_bytes()).await;
    }

    /// The next frame, or `None` once the server closed the connection.
    pub async fn recv(&mut self) -> Option<Value> {
        let line = tokio::time::timeout(WAIT, self.lines.next_line())
            .await
            .unwrap();
        line.ok()
            .flatten()
            .map(|line| serde_json::from_str(&line).unwrap())
    }
}
