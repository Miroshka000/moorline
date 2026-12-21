//! Waiting for long work the way an agent does: `job_status` and `transfer_status` again and
//! again. `status` makes one such call, straight on the service or through the MCP bridge.

use serde_json::{Value, json};
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;

const POLL_INTERVAL: Duration = Duration::from_millis(250);

/// Polls `job` until it ends, at most `wait`; the result's `stdout` holds all of the output.
pub async fn poll_job<F, Fut>(job: &Value, wait: Duration, status: F) -> Value
where
    F: Fn(Value) -> Fut,
    Fut: Future<Output = Value>,
{
    let deadline = Instant::now() + wait;
    let mut stdout = String::new();
    let mut from = json!(0);
    loop {
        let state = status(json!({"job": job, "stdout_from": from})).await;
        stdout.push_str(state["stdout"].as_str().unwrap_or_default());
        from = state["stdout_next"].clone();
        if state["running"] == false {
            let mut done = state;
            done["stdout"] = Value::String(stdout);
            return done;
        }
        assert!(Instant::now() < deadline, "the job did not end: {state}");
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}

/// Polls `transfer` until it is done, at most `wait`; a failed or cancelled transfer panics.
pub async fn poll_transfer<F, Fut>(transfer: &Value, wait: Duration, status: F) -> Value
where
    F: Fn(Value) -> Fut,
    Fut: Future<Output = Value>,
{
    let deadline = Instant::now() + wait;
    loop {
        let progress = status(json!({"transfer": transfer})).await;
        match progress["state"]["state"].as_str() {
            Some("done") => return progress,
            Some("queued" | "running") => {}
            _ => panic!("the transfer did not finish: {progress}"),
        }
        assert!(
            Instant::now() < deadline,
            "the transfer took too long: {progress}"
        );
        tokio::time::sleep(POLL_INTERVAL).await;
    }
}
