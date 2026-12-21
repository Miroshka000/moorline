//! Fuzz body of the bridge protocol: bytes anyone who reaches the app's agent socket can send.
//!
//! Every line goes through the frame types of both directions: what parses must serialize back
//! to one line that parses the same. Then the whole input goes to a real `IpcServer` (its socket
//! or pipe, handshake, call table and cancels) that serves the testkit's `FakeAgentService`. The
//! server must answer only with frames a bridge can read, and without the right token with
//! nothing but `HelloErr`.
//!
//! Input: `[mode, rest…]`. `mode >> 1` below `SEEDS.len()` puts that seed in front of `rest`; an
//! odd `mode` sends a valid `Hello` first, so the fuzzer reaches what an authenticated bridge can.

use moorline_api::agent::ToolName;
use moorline_api::ipc::{ClientFrame, IPC_PROTOCOL_VERSION, Outcome, ServerFrame};
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig};
use moorline_testkit::FakeCore;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::runtime::Runtime;

/// The token the harness's server accepts; the seeds never hold it.
const TOKEN: &str = "i5-fuzz-token-5a1f0c3e9b7d2468";
/// A conversation ends once the server has been quiet this long (or has closed). Leaving then
/// cancels the calls still running, as a bridge that goes away does.
const QUIET: Duration = Duration::from_millis(100);
/// Conversations one server serves before a fresh one replaces it.
const CONVERSATIONS_PER_SERVER: u32 = 1000;
/// How long a replaced server may take to stop its tasks.
const RETIRE: Duration = Duration::from_secs(1);
/// Longest conversation, however chatty the server.
const CONVERSATION: Duration = Duration::from_secs(2);
/// Tries to open the pipe while the server re-arms it after the last connection.
#[cfg(windows)]
const CONNECT_TRIES: u32 = 50;

/// Frames bridges send, well-formed and not: the starting points of the fuzzer.
pub const SEEDS: &[&[u8]] = &[
    b"{\"type\":\"list_tools\",\"id\":1}\n{\"type\":\"cancel\",\"id\":1}\n",
    b"{\"type\":\"request\",\"id\":2,\"method\":\"hosts_list\",\"params\":{}}\n",
    b"{\"type\":\"request\",\"id\":3,\"method\":\"exec\",\"params\":{\"host\":\"web-1\",\"command\":\"uptime\"}}\n",
    b"{\"type\":\"request\",\"id\":4,\"method\":\"fs_read\",\"params\":{\"host\":\"web-1\",\"path\":\"/var/log/app.log\",\"max_lines\":5}}\n",
    b"{\"type\":\"request\",\"id\":5,\"method\":\"exec\",\"params\":{\"host\":\"staging\",\"command\":\"sleep 30\",\"background_after_secs\":0}}\n{\"type\":\"cancel\",\"id\":5}\n",
    b"{\"type\":\"request\",\"id\":6,\"method\":\"forward_open\",\"params\":{\"host\":\"web-1\",\"kind\":{\"type\":\"local\",\"bind_addr\":\"127.0.0.1\",\"bind_port\":0,\"target_host\":\"db\",\"target_port\":5432}}}\n",
    b"{\"type\":\"request\",\"id\":7,\"method\":\"transfer\",\"params\":{\"source\":{\"host\":\"web-1\",\"path\":\"/var/log\"},\"destination\":{\"host\":\"staging\",\"path\":\"/tmp/x\"},\"recursive\":true}}\n",
    b"{\"type\":\"request\",\"id\":8,\"method\":\"no_such_tool\",\"params\":null}\n{\"type\":\"request\",\"id\":9,\"method\":\"exec\",\"params\":[1,2,3]}\n",
    b"{\"type\":\"hello\",\"protocol\":2,\"token\":\"wrong\",\"client\":\"x\\u202e\\n\",\"bridge_version\":\"0\"}\n",
    b"{\"type\":\"hello\",\"protocol\":99,\"token\":\"\",\"client\":\"\",\"bridge_version\":\"\"}\n",
    b"{\"type\":\"handover\"}\n",
    b"{\"type\":\"request\",\"id\":18446744073709551615,\"method\":\"audit_tail\",\"params\":{\"limit\":500}}\n",
    b"{not json\n\xff\xfe\n{\"type\":\"cancel\",\"id\":-1}\n",
    b"[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[[\n",
    b"{\"type\":\"request\",\"id\":10,\"method\":\"docker_logs\",\"params\":{\"host\":\"web-2\",\"container\":\"web; reboot\"}}\n",
    b"{\"type\":\"request\",\"id\":11,\"method\":\"service_action\",\"params\":{\"host\":\"staging\",\"unit\":\"nginx.service\",\"action\":\"restart\"}}\n",
    b"{\"type\":\"request\",\"id\":12,\"method\":\"exec\",\"params\":{\"host\":\"staging\",\"command\":\"sleep 1\"}}\n{\"type\":\"request\",\"id\":12,\"method\":\"exec\",\"params\":{\"host\":\"staging\",\"command\":\"sleep 1\"}}\n",
    b"{\"type\":\"request\",\"id\":13,\"method\":\"exec\",\"params\":{\"host\":\"backup\",\"command\":\"id\"}}\n",
    b"{\"type\":\"hello\",\"protocol\":2,\"token\":\"x\",\"client\":\"c\",\"bridge_version\":\"0\"}\n",
];

/// Sends the bytes in `data` to the app's server and checks what comes back.
pub fn run(data: &[u8]) {
    let _ = conversation(data);
}

/// [`run`], returning what the server wrote (the stable test looks at it).
pub fn conversation(data: &[u8]) -> Vec<u8> {
    let [mode, rest @ ..] = data else {
        return Vec::new();
    };
    let mut wire = SEEDS
        .get(usize::from(mode >> 1))
        .map_or_else(Vec::new, |seed| seed.to_vec());
    wire.extend_from_slice(rest);
    parse_lines(&wire);
    with_harness(|harness| harness.converse(mode & 1 == 1, &wire))
}

/// Each line as a frame of either direction and as a call outcome.
fn parse_lines(wire: &[u8]) {
    for line in wire.split(|byte| *byte == b'\n') {
        let Ok(text) = std::str::from_utf8(line) else {
            continue;
        };
        if let Ok(frame) = serde_json::from_str::<ClientFrame>(text) {
            round_trips(&frame);
            if let ClientFrame::Request(request) = &frame {
                let _ = request.method.parse::<ToolName>();
            }
        }
        if let Ok(frame) = serde_json::from_str::<ServerFrame>(text) {
            round_trips(&frame);
        }
        if let Ok(outcome) = serde_json::from_str::<Outcome>(text) {
            round_trips(&outcome);
        }
    }
}

/// A parsed frame serializes back to one line that parses to the same JSON.
fn round_trips<T: Serialize + DeserializeOwned>(frame: &T) {
    let line = serde_json::to_string(frame).expect("a parsed frame serializes");
    assert!(!line.contains('\n'), "a frame takes two lines: {line}");
    let again: T = serde_json::from_str(&line).expect("a serialized frame parses");
    let json = |frame: &T| serde_json::to_value(frame).expect("a frame is JSON");
    assert_eq!(
        json(&again),
        json(frame),
        "a frame changes on its way: {line}"
    );
}

/// The app's server, on a runtime of its own.
struct Harness {
    runtime: Runtime,
    endpoint: IpcEndpoint,
    _dir: tempfile::TempDir,
}

/// Runs `f` on the current server. After [`CONVERSATIONS_PER_SERVER`] a fresh one replaces it:
/// the fake core keeps every audit record, job and forward, so a long run would only grow.
fn with_harness<T>(f: impl FnOnce(&Harness) -> T) -> T {
    static HARNESS: Mutex<Option<(Harness, u32)>> = Mutex::new(None);
    static GENERATION: AtomicU32 = AtomicU32::new(0);
    let mut slot = HARNESS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if slot
        .as_ref()
        .is_none_or(|(_, served)| *served >= CONVERSATIONS_PER_SERVER)
    {
        if let Some((old, _)) = slot.take() {
            old.runtime.shutdown_timeout(RETIRE);
        }
        let generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        *slot = Some((Harness::start(generation), 0));
    }
    let (harness, served) = slot.as_mut().expect("a server was just started");
    *served += 1;
    f(harness)
}

impl Harness {
    /// A window instance (it never hands its endpoint over) serving the fake core's agent.
    fn start(generation: u32) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("a tokio runtime");
        let dir = tempfile::tempdir().expect("a temp dir");
        std::fs::write(dir.path().join(TOKEN_FILE_NAME), TOKEN).expect("the token file");
        let endpoint = endpoint(dir.path(), generation);
        let config_dir = dir.path().to_owned();
        let bound = endpoint.clone();
        runtime.block_on(async move {
            let token = AgentToken::load(&config_dir).await.expect("the token");
            let config = IpcServerConfig {
                endpoint: bound,
                token,
                app_version: "fuzz".to_owned(),
                headless: false,
            };
            let server = IpcServer::bind(config).await.expect("the endpoint binds");
            let fake = FakeCore::builder().build();
            tokio::spawn(server.serve(Arc::clone(&fake.core.agent)));
        });
        Self {
            runtime,
            endpoint,
            _dir: dir,
        }
    }

    /// One connection: an optional valid `Hello`, then `wire`, while the answers are read.
    fn converse(&self, hello: bool, wire: &[u8]) -> Vec<u8> {
        let answers = self.runtime.block_on(async {
            let Some(stream) = connect(&self.endpoint).await else {
                return Vec::new();
            };
            let (read, mut write) = tokio::io::split(stream);
            let send = async {
                if hello {
                    let _ = write.write_all(hello_line().as_bytes()).await;
                }
                let _ = write.write_all(wire).await;
                // A Unix socket gets EOF; a pipe ends when the conversation is dropped.
                let _ = write.shutdown().await;
            };
            let (_, answers) = tokio::join!(send, listen(read));
            answers
        });
        check_answers(hello, &answers);
        answers
    }
}

fn hello_line() -> String {
    format!(
        "{{\"type\":\"hello\",\"protocol\":{IPC_PROTOCOL_VERSION},\"token\":\"{TOKEN}\",\"client\":\"fuzz\",\"bridge_version\":\"0\"}}\n"
    )
}

/// What the server writes until it closes or stays quiet.
async fn listen(mut read: impl AsyncRead + Unpin) -> Vec<u8> {
    let mut answers = Vec::new();
    let mut buffer = [0u8; 8192];
    let deadline = tokio::time::Instant::now() + CONVERSATION;
    while tokio::time::Instant::now() < deadline {
        match tokio::time::timeout(QUIET, read.read(&mut buffer)).await {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
            Ok(Ok(read)) => answers.extend_from_slice(&buffer[..read]),
        }
    }
    answers
}

/// Only frames a bridge reads; before a valid `Hello`, at most a `HelloErr`. A line cut off by the
/// end of the conversation is left out.
fn check_answers(hello_sent: bool, answers: &[u8]) {
    let complete = answers
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(&answers[..0], |end| &answers[..end]);
    let mut authenticated = false;
    let lines = complete.split(|byte| *byte == b'\n');
    for (n, line) in lines.filter(|line| !line.is_empty()).enumerate() {
        let frame: ServerFrame = serde_json::from_slice(line).unwrap_or_else(|error| {
            panic!(
                "the server wrote a frame no bridge reads ({error}): {}",
                String::from_utf8_lossy(line)
            )
        });
        match frame {
            ServerFrame::HelloOk { .. } => {
                assert!(n == 0 && hello_sent, "HelloOk without the token's Hello");
                authenticated = true;
            }
            ServerFrame::HelloErr { .. } => assert_eq!(n, 0, "HelloErr after the handshake"),
            other => assert!(authenticated, "answered without a valid Hello: {other:?}"),
        }
    }
}

#[cfg(unix)]
fn endpoint(dir: &Path, _generation: u32) -> IpcEndpoint {
    IpcEndpoint::at(dir.join("run").join("agent.sock"))
}

#[cfg(windows)]
fn endpoint(_dir: &Path, generation: u32) -> IpcEndpoint {
    IpcEndpoint::at(format!(
        r"\\.\pipe\moorline-i5-fuzz-{}-{generation}",
        std::process::id()
    ))
}

#[cfg(unix)]
async fn connect(endpoint: &IpcEndpoint) -> Option<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(endpoint.as_os_str())
        .await
        .ok()
}

#[cfg(windows)]
async fn connect(
    endpoint: &IpcEndpoint,
) -> Option<tokio::net::windows::named_pipe::NamedPipeClient> {
    let options = tokio::net::windows::named_pipe::ClientOptions::new();
    for _ in 0..CONNECT_TRIES {
        if let Ok(client) = options.open(endpoint.as_os_str()) {
            return Some(client);
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    None
}
