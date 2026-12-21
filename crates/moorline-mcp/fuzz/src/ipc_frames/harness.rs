use super::frames::check_answers;
use super::transport::{connect, endpoint};
use moorline_api::ipc::IPC_PROTOCOL_VERSION;
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig};
use moorline_testkit::FakeCore;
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

/// The app's server, on a runtime of its own.
pub(super) struct Harness {
    runtime: Runtime,
    endpoint: IpcEndpoint,
    _dir: tempfile::TempDir,
}

/// Runs `f` on the current server. After [`CONVERSATIONS_PER_SERVER`] a fresh one replaces it:
/// the fake core keeps every audit record, job and forward, so a long run would only grow.
pub(super) fn with_harness<T>(f: impl FnOnce(&Harness) -> T) -> T {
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
    pub(super) fn converse(&self, hello: bool, wire: &[u8]) -> Vec<u8> {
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
