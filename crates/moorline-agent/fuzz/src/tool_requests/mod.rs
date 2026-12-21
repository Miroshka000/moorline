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

mod promises;
mod recorder;
mod requests;
mod rig;

use moorline_api::KError;
use moorline_api::agent::{CallContext, dispatch};
use promises::Called;
pub use requests::{Call, is_quoted_words};
use rig::Rig;
use serde_json::Value;
use std::time::Duration;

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
        let command = params.get("command").and_then(Value::as_str);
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
        let called = Called {
            tool: call.tool,
            command,
            params: &params,
            refused,
        };
        promises::check(&called, &touches);
        if let Ok(Ok(value)) = &result {
            last_id = requests::first_id(value).or(last_id);
        }
        reached.push(format!("{}: {touches:?}", call.tool));
    }
    reached
}
