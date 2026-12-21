//! Secrets an agent writes, reads or passes on stdin never come back in a tool result and never
//! reach the audit log, the event bus or a log line (docs/security/audit-r2.md, "Secret leaks").
//! The approval bar is the one place that shows a command and its stdin whole, by design; these
//! calls run on `staging` ("no questions"), so nothing asks.

mod security_support;

use moorline_api::agent::ToolName;
use moorline_api::event::CoreEvent;
use moorline_testkit::ScriptedApprover;
use security_support::Rig;
use security_support::log_capture::logged;
use serde_json::{Value, json};
use tokio::sync::broadcast::error::TryRecvError;

const AWS_KEY_ID: &str = "AKIAI5SECURITYTEST7Q";
const GITHUB_TOKEN: &str = "ghp_I5secTokenAbCdEfGhIjKlMnOpQrStUvWx0123";
const DB_PASSWORD: &str = "I5-hunter2-db-password";
const KEY_BODY: &str =
    "b3BlbnNzaC1rZXktdjEAAAAABG5vbmUAAAAEbm9uZQAAAAAAAAABAAAAMwAAAAtzc2gtZWQyNTUxOQAAACDI5";

fn env_file() -> String {
    format!(
        "AWS_ACCESS_KEY_ID={AWS_KEY_ID}\nGITHUB_TOKEN={GITHUB_TOKEN}\nDB_PASSWORD={DB_PASSWORD}\n\
         -----BEGIN OPENSSH PRIVATE KEY-----\n{KEY_BODY}\n-----END OPENSSH PRIVATE KEY-----\n"
    )
}

/// Everything the bus carried so far, as JSON.
fn drained(events: &mut tokio::sync::broadcast::Receiver<CoreEvent>) -> String {
    let mut seen = String::new();
    loop {
        match events.try_recv() {
            Ok(event) => seen.push_str(&serde_json::to_string(&event).expect("events are JSON")),
            Err(TryRecvError::Lagged(_)) => continue,
            Err(TryRecvError::Empty | TryRecvError::Closed) => return seen,
        }
    }
}

#[tokio::test]
async fn secrets_stay_out_of_results_audit_events_and_logs() {
    logged();
    let rig = Rig::new(ScriptedApprover::denying());
    let mut events = rig.fake.core.events.subscribe();
    let file = "/tmp/i5-secrets/.env";
    let mut results: Vec<Value> = Vec::new();
    let write =
        json!({"host": "staging", "path": file, "content": env_file(), "create_dirs": true});
    rig.call(ToolName::FsWrite, write).await.unwrap();
    let read = json!({"host": "staging", "path": file});
    results.push(rig.call(ToolName::FsRead, read).await.unwrap());
    let stdin = json!({"host": "staging", "command": "cat", "stdin": env_file()});
    results.push(rig.call(ToolName::Exec, stdin).await.unwrap());
    let echo = json!({"host": "staging", "command": format!("echo {GITHUB_TOKEN}")});
    results.push(rig.call(ToolName::Exec, echo).await.unwrap());
    let grep = json!({"host": "staging", "source": {"source": "file", "path": file}, "grep": "="});
    results.push(rig.call(ToolName::Logs, grep).await.unwrap());

    let shown = Value::Array(results).to_string();
    let audit = serde_json::to_string(&rig.fake.core.audit.tail(100, None).await.unwrap())
        .expect("the audit log is JSON");
    let bus = drained(&mut events);
    let logs = logged();
    assert!(
        bus.contains("audit_appended") && shown.contains("redacted"),
        "the calls ran and were audited: {bus}\n{shown}"
    );
    for secret in [AWS_KEY_ID, GITHUB_TOKEN, DB_PASSWORD, KEY_BODY] {
        assert!(!shown.contains(secret), "a result shows {secret}: {shown}");
        assert!(
            !audit.contains(secret),
            "the audit log keeps {secret}: {audit}"
        );
        assert!(!bus.contains(secret), "an event carries {secret}: {bus}");
        assert!(!logs.contains(secret), "a log line holds {secret}: {logs}");
    }
}

#[tokio::test]
async fn the_approval_bar_shows_what_runs_and_the_audit_keeps_it_redacted() {
    let rig = Rig::new(ScriptedApprover::denying());
    // `web-1` asks before a command: the question shows it whole, stdin included.
    let call = json!({"host": "web-1", "command": format!("deploy --token {GITHUB_TOKEN}"), "stdin": DB_PASSWORD});
    let refused = rig.call(ToolName::Exec, call).await;
    assert!(refused.is_err(), "{refused:?}");
    let asked = rig.approver.requests();
    let detail = &asked.last().expect("a question").detail;
    assert!(
        detail.contains(GITHUB_TOKEN) && detail.contains(DB_PASSWORD),
        "{detail}"
    );
    let audit = serde_json::to_string(&rig.fake.core.audit.tail(1, None).await.unwrap())
        .expect("the audit log is JSON");
    assert!(
        !audit.contains(GITHUB_TOKEN) && !audit.contains(DB_PASSWORD),
        "{audit}"
    );
}
