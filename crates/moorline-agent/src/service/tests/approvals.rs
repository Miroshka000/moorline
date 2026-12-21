use super::rig::{Rig, WAIT, cx};
use moorline_api::KError;
use moorline_api::agent::{ApprovalDecision, ApprovalOutcome, ExecReq, RuleAction, ToolName};
use moorline_api::event::CoreEvent;
use moorline_api::model::AuditOutcome;
use moorline_testkit::{ApprovalStep, ScriptedApprover};
use serde_json::json;

fn exec(host: &str, command: &str) -> serde_json::Value {
    json!({"host": host, "command": command})
}

#[tokio::test]
async fn a_grant_answers_only_the_same_subject_from_the_same_client() {
    let approver = ScriptedApprover::denying();
    approver.push(ApprovalStep::Answer(ApprovalDecision::AllowFor {
        minutes: 10,
    }));
    let rig = Rig::with(approver);
    let done = rig
        .call(
            "claude-code",
            ToolName::Exec,
            exec("web-2", "echo deployed"),
        )
        .await
        .unwrap();
    assert_eq!(done["stdout"], "deployed\n");
    let asked = &rig.approver.requests()[0];
    assert_eq!(
        (asked.tool, asked.detail.as_str(), asked.grantable),
        (ToolName::Exec, "echo deployed", true)
    );
    assert_eq!(asked.hosts[0].label, "web-2");
    assert_eq!(rig.last_outcome().await, AuditOutcome::ApprovedByUser);

    rig.call(
        "claude-code",
        ToolName::Exec,
        exec("web-2", "echo deployed"),
    )
    .await
    .unwrap();
    assert_eq!(
        rig.approver.requests().len(),
        1,
        "the grant answers the same call"
    );
    for (client, host, command) in [
        ("claude-desktop", "web-2", "echo deployed"),
        ("claude-code", "web-2", "echo deployed again"),
        ("claude-code", "web-1", "echo deployed"),
    ] {
        let other = rig.call(client, ToolName::Exec, exec(host, command)).await;
        assert!(
            matches!(other, Err(KError::UserDenied)),
            "{client} {host} {command}: {other:?}"
        );
        assert_eq!(rig.last_outcome().await, AuditOutcome::DeniedByUser);
    }
}

#[tokio::test]
async fn always_saves_an_exact_allow_rule_for_every_client() {
    let approver = ScriptedApprover::denying();
    approver.push(ApprovalStep::Answer(ApprovalDecision::AllowAlways));
    let rig = Rig::with(approver);
    rig.call("a", ToolName::Exec, exec("web-2", "make build"))
        .await
        .unwrap();
    let rules = rig.fake.core.hosts.agent_settings().await.unwrap().rules;
    let saved = rules.last().unwrap();
    assert_eq!(saved.to_string(), "exec(make build)");
    assert_eq!(
        (saved.action, saved.client.as_deref()),
        (RuleAction::Allow, None)
    );
    rig.call("b", ToolName::Exec, exec("web-2", "make build"))
        .await
        .unwrap();
    assert_eq!(rig.approver.requests().len(), 1);
}

#[tokio::test]
async fn an_unanswered_approval_times_out_and_leaves_the_bar() {
    let rig = Rig::with(ScriptedApprover::hanging());
    rig.settings(|s| s.approval_timeout_secs = 1).await;
    let mut events = rig.fake.core.events.subscribe();
    let result = rig.call("t", ToolName::Exec, exec("web-2", "make")).await;
    assert!(
        matches!(result, Err(KError::ApprovalTimeout { secs: 1 })),
        "{result:?}"
    );
    let id = rig.approver.requests()[0].id;
    let withdrawn = rig.approver.wait_withdrawn(id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::TimedOut));
    assert_eq!(rig.last_outcome().await, AuditOutcome::ApprovalTimedOut);
    let mut resolved = None;
    while let Ok(event) = events.try_recv() {
        if let CoreEvent::ApprovalResolved { id: done, outcome } = event {
            resolved = Some((done, outcome));
        }
    }
    assert_eq!(resolved, Some((id, ApprovalOutcome::TimedOut)));
}

#[tokio::test]
async fn cancelling_a_call_withdraws_its_approval_and_audits_the_cancel() {
    let rig = std::sync::Arc::new(Rig::with(ScriptedApprover::hanging()));
    let caller = std::sync::Arc::clone(&rig);
    let call = tokio::spawn(async move {
        let req: ExecReq = serde_json::from_value(exec("web-2", "make")).unwrap();
        caller.agent.exec(&cx("bridge"), req).await
    });
    let requests = rig
        .approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    let withdrawn = rig.approver.wait_withdrawn(requests[0].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));
    let deadline = tokio::time::Instant::now() + WAIT;
    while rig.last_outcome().await != AuditOutcome::Cancelled {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the cancel is not audited"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}
