//! The calls one connection runs. Each runs in its own task, so answers go out in the order calls
//! finish. Whoever removes a call from the table answers it: the call itself when it ends, or a
//! cancel, which aborts the task (its future is dropped, so a pending approval is withdrawn) and
//! answers `Cancelled`. Every request therefore gets exactly one response.

use super::in_flight::InFlightGuard;
use super::outbox::Outbox;
use super::shared::{Phase, Shared};
use crate::ipc::refusals::handing_over;
use crate::sync::locked;
use futures::FutureExt;
use moorline_api::agent::{AgentService, CallContext, ToolName, dispatch};
use moorline_api::ipc::{Outcome, Request, Response, ServerFrame};
use moorline_api::{KError, KResult};
use serde_json::Value;
use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex};
use tokio::task::AbortHandle;

type Running = Arc<Mutex<HashMap<u64, AbortHandle>>>;

pub(super) struct Calls {
    shared: Arc<Shared>,
    outbox: Outbox,
    cx: CallContext,
    running: Running,
}

impl Calls {
    pub(super) fn new(shared: Arc<Shared>, outbox: Outbox, cx: CallContext) -> Self {
        Self {
            shared,
            outbox,
            cx,
            running: Arc::default(),
        }
    }

    pub(super) fn start(&self, request: Request) {
        let Request { id, method, params } = request;
        let tool = match method.parse::<ToolName>() {
            Ok(tool) => tool,
            Err(e) => return answer(&self.outbox, id, Err(e)),
        };
        if self.shared.phase() != Phase::Serving {
            return answer(&self.outbox, id, Err(handing_over()));
        }
        let mut running = locked(&self.running);
        if let Err(e) = self.admit(&running, id) {
            drop(running);
            return answer(&self.outbox, id, Err(e));
        }
        // The table stays locked until the task is in it, so the task cannot finish unseen.
        let call = Call {
            agent: Arc::clone(&self.shared.agent),
            cx: self.cx.clone(),
            tool,
            params,
            id,
            running: Arc::clone(&self.running),
            outbox: self.outbox.clone(),
            _in_flight: self.shared.in_flight.enter(),
        };
        let task = tokio::spawn(call.run());
        running.insert(id, task.abort_handle());
    }

    /// The bridge gave up on call `id`: stop it and answer `Cancelled`.
    pub(super) fn cancel(&self, id: u64) {
        let Some(task) = locked(&self.running).remove(&id) else {
            return;
        };
        task.abort();
        answer(&self.outbox, id, Err(KError::Cancelled));
    }

    /// The connection is gone: stop everything it started, nobody waits for answers.
    pub(super) fn cancel_all(&self) {
        let running: Vec<_> = locked(&self.running).drain().collect();
        for (_, task) in running {
            task.abort();
        }
    }

    fn admit(&self, running: &HashMap<u64, AbortHandle>, id: u64) -> KResult<()> {
        if running.contains_key(&id) {
            return Err(KError::Invalid(format!("request {id} is already running")));
        }
        let limit = self.shared.limits.calls_per_connection;
        if running.len() >= limit {
            return Err(KError::Invalid(format!(
                "more than {limit} calls at once on one connection"
            )));
        }
        Ok(())
    }
}

/// One running call; dropping it (when it ends or is aborted) releases its in-flight slot.
struct Call {
    agent: Arc<dyn AgentService>,
    cx: CallContext,
    tool: ToolName,
    params: Value,
    id: u64,
    running: Running,
    outbox: Outbox,
    _in_flight: InFlightGuard,
}

impl Call {
    async fn run(self) {
        let outcome = outcome(&*self.agent, &self.cx, self.tool, self.params).await;
        let still_wanted = locked(&self.running).remove(&self.id).is_some();
        if still_wanted {
            answer(&self.outbox, self.id, outcome);
        }
    }
}

async fn outcome(
    agent: &dyn AgentService,
    cx: &CallContext,
    tool: ToolName,
    params: Value,
) -> KResult<Value> {
    let call = dispatch(agent, cx, tool, params);
    guarded(tool, call).await.map_err(|e| said_once(tool, e))
}

/// `dispatch` reports a request it cannot decode as `Invalid("{tool}: {serde error}")`, and when
/// a checked type (`RemotePath`, ...) refused the value, that serde error is already an
/// `Invalid` text: "invalid input: fs_read: invalid input: ..." becomes "invalid input: fs_read: ...".
fn said_once(tool: ToolName, error: KError) -> KError {
    let KError::Invalid(message) = &error else {
        return error;
    };
    let doubled = format!("{tool}: {}", KError::Invalid(String::new()));
    match message.strip_prefix(&doubled) {
        Some(reason) => KError::Invalid(format!("{tool}: {reason}")),
        None => error,
    }
}

/// A panicking tool still answers (`Internal`), or the bridge would wait for it forever.
async fn guarded(tool: ToolName, call: impl Future<Output = KResult<Value>>) -> KResult<Value> {
    AssertUnwindSafe(call)
        .catch_unwind()
        .await
        .unwrap_or_else(|_| {
            tracing::error!(%tool, "a tool call panicked");
            Err(KError::Internal(format!("{tool} failed unexpectedly")))
        })
}

fn answer(outbox: &Outbox, id: u64, outcome: KResult<Value>) {
    let outcome = match outcome {
        Ok(value) => Outcome::Ok(value),
        Err(error) => Outcome::Err(error),
    };
    outbox.send(ServerFrame::Response(Response { id, outcome }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_refused_argument_says_invalid_input_once() {
        let core = moorline_testkit::FakeCore::builder().build();
        let cx = CallContext {
            client: "test".to_owned(),
        };
        let params = serde_json::json!({"host": "web-1", "path": "../../etc"});
        let refused = outcome(&*core.core.agent, &cx, ToolName::FsRead, params).await;
        assert_eq!(
            refused.unwrap_err().to_string(),
            "invalid input: fs_read: path must be absolute"
        );
        let unrelated = said_once(
            ToolName::FsRead,
            KError::Invalid("x: invalid input: y".into()),
        );
        assert_eq!(unrelated.to_string(), "invalid input: x: invalid input: y");
    }

    #[tokio::test]
    async fn a_panicking_tool_still_answers() {
        let panicked = guarded(ToolName::Exec, async { panic!("a bug in a tool") }).await;
        assert!(
            matches!(panicked, Err(KError::Internal(ref m)) if m == "exec failed unexpectedly"),
            "{panicked:?}"
        );
        let fine = guarded(ToolName::Exec, async { Ok(Value::Bool(true)) }).await;
        assert_eq!(fine.unwrap(), Value::Bool(true));
    }
}
