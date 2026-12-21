//! Holes closed after the review: secrets read piece by piece, grants reused with other input,
//! calls cancelled before their decision.

use super::rig::{Rig, WAIT, cx};
use async_trait::async_trait;
use moorline_api::KError;
use moorline_api::agent::{ApprovalDecision, FsReadReq, ToolName};
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::model::AuditOutcome;
use moorline_api::secret::Secret;
use moorline_testkit::fixtures::ids;
use moorline_testkit::{ApprovalStep, ScriptedApprover};
use serde_json::json;
use std::sync::Arc;

/// A fake key: the shape the redaction looks for, no real key.
const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAABG5vbmU=\n\
AAAAMwAAAAtzc2gtZWQyNTUxOQ==\nQUJDREVGR0hJSktMTU5PUA==\n-----END OPENSSH PRIVATE KEY-----\n";
const BODY: [&str; 3] = ["b3BlbnNz", "AAAAMwAA", "QUJDREVG"];

fn leaks(text: &str) -> bool {
    BODY.iter().any(|part| text.contains(part))
}

#[tokio::test]
async fn a_key_read_line_by_line_stays_hidden() {
    let rig = Rig::new();
    let path = "/home/deploy/notes-key.txt";
    let file = format!("first line\n{KEY}last line\n");
    rig.fake
        .fs_world
        .write_file(ids::WEB_1, path, file.into_bytes())
        .unwrap();
    let mut cursor = None;
    let mut pages = Vec::new();
    loop {
        let req = json!({"host": "web-1", "path": path, "max_lines": 1, "cursor": cursor});
        let page = rig.call("t", ToolName::FsRead, req).await.unwrap();
        pages.push(page["content"].as_str().unwrap().to_owned());
        cursor = page["next_cursor"].as_str().map(str::to_owned);
        if cursor.is_none() {
            break;
        }
    }
    assert!(pages.iter().all(|p| !leaks(p)), "{pages:?}");
    assert_eq!(pages.first().map(String::as_str), Some("first line\n"));
    assert_eq!(pages.last().map(String::as_str), Some("last line\n"));
    let whole = json!({"host": "web-1", "path": path});
    let whole = rig.call("t", ToolName::FsRead, whole).await.unwrap();
    assert!(!leaks(whole["content"].as_str().unwrap()));
    assert!(
        whole["sha256"].is_null(),
        "no hash of a file with hidden secrets"
    );
}

#[tokio::test]
async fn a_key_in_a_log_file_never_shows_a_line() {
    let rig = Rig::new();
    let path = "/var/log/keys.log";
    let file = format!("start\n{KEY}end\n");
    rig.fake
        .fs_world
        .write_file(ids::WEB_1, path, file.into_bytes())
        .unwrap();
    for grep in [None, Some(BODY[1]), Some("AAAA")] {
        let req =
            json!({"host": "web-1", "source": {"source": "file", "path": path}, "grep": grep});
        let text = rig.call("t", ToolName::Logs, req).await.unwrap();
        assert!(!leaks(text["text"].as_str().unwrap()), "{grep:?}: {text}");
    }
}

#[tokio::test]
async fn a_grant_with_stdin_or_a_folder_covers_only_that_input() {
    let grant = || ApprovalStep::Answer(ApprovalDecision::AllowFor { minutes: 10 });
    let rig = Rig::with(ScriptedApprover::denying());
    rig.approver.push(grant());
    let script = |stdin: &str| json!({"host": "web-2", "command": "cat", "stdin": stdin});
    rig.call("t", ToolName::Exec, script("echo one\n"))
        .await
        .unwrap();
    rig.call("t", ToolName::Exec, script("echo one\n"))
        .await
        .unwrap();
    assert_eq!(
        rig.approver.requests().len(),
        1,
        "the same input is granted"
    );
    let other = rig.call("t", ToolName::Exec, script("echo two\n")).await;
    assert!(matches!(other, Err(KError::UserDenied)), "{other:?}");

    rig.approver.push(grant());
    let make = |cwd: &str| json!({"host": "web-2", "command": "make", "cwd": cwd});
    rig.call("t", ToolName::Exec, make("/srv/www"))
        .await
        .unwrap();
    rig.call("t", ToolName::Exec, make("/srv/www"))
        .await
        .unwrap();
    let elsewhere = rig.call("t", ToolName::Exec, make("/tmp")).await;
    assert!(
        matches!(elsewhere, Err(KError::UserDenied)),
        "{elsewhere:?}"
    );
}

/// Dialogs nobody answers: a connection waits on the host key forever.
struct Unanswered;

#[async_trait]
impl Interaction for Unanswered {
    async fn confirm_host_key(&self, _q: HostKeyQuestion) -> HostKeyDecision {
        std::future::pending().await
    }

    async fn prompt(&self, _q: PromptQuestion) -> Option<Vec<Secret>> {
        std::future::pending().await
    }

    async fn confirm_agent_signature(&self, _q: AgentSignQuestion) -> AgentSignDecision {
        std::future::pending().await
    }
}

#[tokio::test]
async fn a_call_cancelled_before_its_decision_is_audited() {
    let rig = Arc::new(Rig::with_interaction(
        ScriptedApprover::denying(),
        Arc::new(Unanswered),
    ));
    let caller = Arc::clone(&rig);
    // `staging` has no known host key: the connection for its real path waits on the dialog.
    let call = tokio::spawn(async move {
        let req: FsReadReq =
            serde_json::from_value(json!({"host": "staging", "path": "/etc/hostname"})).unwrap();
        moorline_api::agent::AgentService::fs_read(&caller.agent, &cx("bridge"), req).await
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let last = rig.last_audit().await.record;
        if (last.tool.as_str(), &last.outcome) == ("fs_read", &AuditOutcome::Cancelled) {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "no cancel record: {last:?}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}
