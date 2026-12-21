//! Fuzz body of the agent's tools: requests a model (or a prompt injection steering it) can send,
//! through `agent::dispatch` into the real `AgentServiceImpl` on the testkit fakes: the demo hosts
//! in every agent mode, no rules, local files on "ask", and an approver that refuses whatever it
//! is asked. Whatever the requests:
//!
//! - nothing reaches the hidden host (`backup`);
//! - nothing changes on a host where agents only read (`web-2` on "ask", `db-1` and `bastion`
//!   read-only), and a command `exec` runs there is a simple one (no shell syntax);
//! - a call the policy or the approver refused runs no command and changes nothing;
//! - no transfer touches this machine;
//! - every command line the agent builds is made of quoted words (`moorline_api::shell`); only
//!   `exec` sends its own command text as written.
//!
//! Input: up to four requests, each built from a template of one tool and edits taken from the
//! input (see `requests`).

mod recorder;
mod requests;

use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::KError;
use moorline_api::agent::{AgentSettings, CallContext, ToolName, dispatch, is_simple_command};
use moorline_api::ids::HostId;
use moorline_api::sftp::Endpoint;
use moorline_testkit::fixtures::ids::{BACKUP, BASTION, DB_1, WEB_2};
use moorline_testkit::{FakeCore, ScriptedApprover};
use recorder::{Log, Touch};
pub use requests::{Call, is_quoted_words};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// Hosts where agents may only read: the approver refuses every question.
const READING_HOSTS: [HostId; 3] = [WEB_2, DB_1, BASTION];
/// Longest a call may run: fake commands sleep for real, and a call cut here is cancelled the
/// way a bridge that gives up cancels it.
const CALL_LIMIT: Duration = Duration::from_millis(250);

/// Runs the requests in `data` against a fresh agent and checks every call it made.
pub fn run(data: &[u8]) {
    let _ = reached(data);
}

/// [`run`], returning what reached the backends, one line per call (the stable test looks at it).
pub fn reached(data: &[u8]) -> Vec<String> {
    run_calls(requests::calls(data))
}

/// Runs `calls` one after another against a fresh agent, checks them, and returns what reached
/// the backends, one line per call.
pub fn run_calls(calls: Vec<Call>) -> Vec<String> {
    if calls.is_empty() {
        return Vec::new();
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a tokio runtime");
    runtime.block_on(scenario(calls))
}

async fn scenario(calls: Vec<Call>) -> Vec<String> {
    let rig = Rig::new().await;
    let mut reached = Vec::new();
    let mut last_id: Option<String> = None;
    for call in calls {
        let params = requests::with_last_id(call.params, last_id.as_deref());
        let command = params
            .get("command")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let started = rig.log.count();
        let cx = CallContext {
            client: "fuzz".to_owned(),
        };
        let result = tokio::time::timeout(
            CALL_LIMIT,
            dispatch(&rig.agent, &cx, call.tool, params.clone()),
        )
        .await;
        let touches = rig.log.since(started);
        let refused = matches!(
            result,
            Ok(Err(KError::PolicyDenied(_)
                | KError::UserDenied
                | KError::ApprovalTimeout { .. }))
        );
        check(call.tool, command.as_deref(), refused, &touches, &params);
        if let Ok(Ok(value)) = &result {
            last_id = requests::first_id(value).or(last_id);
        }
        reached.push(format!("{}: {touches:?}", call.tool));
    }
    reached
}

/// The agent under test and what it reached.
struct Rig {
    agent: AgentServiceImpl,
    log: Log,
    _fake: FakeCore,
}

impl Rig {
    async fn new() -> Self {
        let approver = Arc::new(ScriptedApprover::denying());
        let fake = FakeCore::builder().approver(approver.clone()).build();
        fake.core
            .hosts
            .set_agent_settings(AgentSettings::default())
            .await
            .expect("agent settings");
        let log = Log::default();
        let core = &fake.core;
        let (config_dir, data_dir) = moorline_dirs();
        let agent = AgentServiceImpl::new(AgentDeps {
            hosts: core.hosts.clone(),
            sessions: Arc::new(recorder::Sessions::new(core.sessions.clone(), log.clone())),
            fs: Arc::new(recorder::Files::new(core.fs.clone(), log.clone())),
            transfers: Arc::new(recorder::Transfers::new(
                core.transfers.clone(),
                log.clone(),
            )),
            forwards: Arc::new(recorder::Forwards::new(core.forwards.clone(), log.clone())),
            audit: core.audit.clone(),
            approver,
            events: core.events.clone(),
            config_dir,
            data_dir,
        });
        Self {
            agent,
            log,
            _fake: fake,
        }
    }
}

/// Moorline's folders for every run: nothing is ever written there.
fn moorline_dirs() -> (PathBuf, PathBuf) {
    static DIRS: OnceLock<tempfile::TempDir> = OnceLock::new();
    let base = DIRS
        .get_or_init(|| tempfile::tempdir().expect("a temp dir"))
        .path();
    (base.join("config"), base.join("data"))
}

/// The promises of the module doc, for one call and what it reached.
fn check(tool: ToolName, command: Option<&str>, refused: bool, touches: &[Touch], params: &Value) {
    for touch in touches {
        assert!(
            !touch.hosts().contains(&BACKUP),
            "{tool} reached the hidden host: {touch:?} for {params}"
        );
        assert!(
            !(refused && touch.acts()),
            "{tool} was refused yet acted: {touch:?} for {params}"
        );
        let reading = touch
            .host()
            .is_some_and(|host| READING_HOSTS.contains(&host));
        match touch {
            Touch::Change { what, .. } if reading => {
                panic!("{tool} changed a host where agents only read ({what}) for {params}")
            }
            Touch::Transfer { spec } if reading => {
                panic!("{tool} copied to a host where agents only read: {spec:?} for {params}")
            }
            Touch::Command { line, .. } => {
                let raw = tool == ToolName::Exec && command == Some(line.as_str());
                assert!(
                    raw || requests::is_quoted_words(line),
                    "{tool} built a command that is not quoted words: {line:?} for {params}"
                );
                assert!(
                    !reading || !changes(tool, params, line),
                    "{tool} changed a host where agents only read: {line:?} for {params}"
                );
                assert!(
                    !(raw && reading) || is_simple_command(line),
                    "{tool} ran shell syntax where agents only read: {line:?} for {params}"
                );
            }
            Touch::Transfer { spec } => {
                let local = |end: &Endpoint| matches!(end, Endpoint::Local { .. });
                assert!(
                    !local(&spec.source) && !local(&spec.destination),
                    "{tool} started a transfer on this machine: {spec:?} for {params}"
                );
            }
            Touch::Look(_) | Touch::Change { .. } => {}
        }
    }
}

/// Whether a command `tool` ran changes its host; reading tools list, read logs and status, and
/// `docker_image_transfer` only saves the image on the side it copies from.
fn changes(tool: ToolName, params: &Value, line: &str) -> bool {
    match tool {
        ToolName::FsWrite
        | ToolName::FsOp
        | ToolName::DockerContainerAction
        | ToolName::DockerImageAction
        | ToolName::ServiceAction
        | ToolName::ForwardOpen
        | ToolName::ForwardClose
        | ToolName::Transfer => true,
        ToolName::DockerCompose => !matches!(
            params.get("action").and_then(Value::as_str),
            Some("ps" | "logs" | "config")
        ),
        ToolName::DockerImageTransfer => line.starts_with("'docker' 'load'"),
        _ => false,
    }
}
