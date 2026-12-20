//! The fake agent service: policy through `evaluate`, approvals with timeout, cancel and grants,
//! hidden hosts, the audit trail, and routing through `agent::dispatch` as the IPC server does.

use moorline_api::KError;
use moorline_api::agent::*;
use moorline_api::model::AuditOutcome;
use moorline_testkit::fixtures::{ids, new_host};
use moorline_testkit::{ApprovalStep, FakeCore, ScriptedApprover};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(5);

fn cx(client: &str) -> CallContext {
    CallContext {
        client: client.into(),
    }
}

fn exec_req(host: &str, command: &str) -> ExecReq {
    serde_json::from_value(json!({"host": host, "command": command})).unwrap()
}

fn core_with(approver: Arc<ScriptedApprover>) -> FakeCore {
    FakeCore::builder().approver(approver).build()
}

async fn last_outcome(core: &FakeCore) -> AuditOutcome {
    core.core.audit.tail(1, None).await.unwrap()[0]
        .record
        .outcome
        .clone()
}

#[tokio::test]
async fn listings_hide_hidden_hosts_and_refs_resolve_by_id_or_unique_label() {
    let core = FakeCore::builder().build();
    let hosts = core
        .core
        .agent
        .hosts_list(&cx("t"), HostsListReq::default())
        .await
        .unwrap();
    assert_eq!(hosts.len(), 5);
    assert!(hosts.iter().all(|h| h.label != "backup"));
    let by_id = HostReq {
        host: ids::WEB_1.to_string(),
    };
    assert_eq!(
        core.core
            .agent
            .host_status(&cx("t"), by_id)
            .await
            .unwrap()
            .host
            .label,
        "web-1"
    );
    let hidden = core
        .core
        .agent
        .host_status(
            &cx("t"),
            HostReq {
                host: "backup".into(),
            },
        )
        .await;
    assert!(matches!(hidden, Err(KError::NotFound(_))), "{hidden:?}");
    let mut twin = new_host("web-1", "10.9.9.9");
    twin.agent_mode = AgentMode::Ask;
    core.core.hosts.upsert_host(twin).await.unwrap();
    let ambiguous = core
        .core
        .agent
        .host_status(
            &cx("t"),
            HostReq {
                host: "web-1".into(),
            },
        )
        .await;
    assert!(
        matches!(ambiguous, Err(KError::Ambiguous { ref candidates, .. }) if candidates.len() == 2)
    );
}

#[tokio::test]
async fn read_only_hosts_refuse_changes_and_the_refusal_is_audited() {
    let core = FakeCore::builder().build();
    let result = core
        .core
        .agent
        .exec(&cx("t"), exec_req("db-1", "touch /tmp/x"))
        .await;
    assert!(matches!(result, Err(KError::PolicyDenied(_))), "{result:?}");
    assert_eq!(last_outcome(&core).await, AuditOutcome::DeniedByPolicy);
    let read = core
        .core
        .agent
        .exec(&cx("t"), exec_req("db-1", "uptime"))
        .await
        .unwrap();
    assert!(matches!(read, ExecResult::Done(ref out) if out.stdout.contains("load average")));
}

#[tokio::test]
async fn ask_mode_waits_for_the_approver_and_grants_last_for_their_client() {
    let approver = Arc::new(ScriptedApprover::denying());
    approver.push(ApprovalStep::Answer(ApprovalDecision::AllowFor {
        minutes: 10,
    }));
    let core = core_with(approver.clone());
    let done = core
        .core
        .agent
        .exec(&cx("claude-code"), exec_req("web-2", "echo deployed"))
        .await
        .unwrap();
    assert!(matches!(done, ExecResult::Done(ref out) if out.stdout == "deployed\n"));
    let asked = &approver.requests()[0];
    assert_eq!(
        (asked.tool, asked.detail.as_str(), asked.grantable),
        (ToolName::Exec, "echo deployed", true)
    );
    assert_eq!(last_outcome(&core).await, AuditOutcome::ApprovedByUser);

    core.core
        .agent
        .exec(&cx("claude-code"), exec_req("web-2", "echo deployed"))
        .await
        .unwrap();
    assert_eq!(
        approver.requests().len(),
        1,
        "the grant answers the same call from the same client"
    );
    let other = core
        .core
        .agent
        .exec(&cx("claude-desktop"), exec_req("web-2", "echo deployed"))
        .await;
    assert!(
        matches!(other, Err(KError::UserDenied)),
        "another client still asks: {other:?}"
    );
    assert_eq!(last_outcome(&core).await, AuditOutcome::DeniedByUser);
}

#[tokio::test]
async fn an_unanswered_approval_times_out_and_is_withdrawn() {
    let approver = Arc::new(ScriptedApprover::hanging());
    let core = core_with(approver.clone());
    let mut settings = core.core.hosts.agent_settings().await.unwrap();
    settings.approval_timeout_secs = 1;
    core.core.hosts.set_agent_settings(settings).await.unwrap();
    let result = core
        .core
        .agent
        .exec(&cx("t"), exec_req("web-2", "reboot"))
        .await;
    assert!(
        matches!(result, Err(KError::ApprovalTimeout { secs: 1 })),
        "{result:?}"
    );
    let id = approver.requests()[0].id;
    assert_eq!(
        approver.wait_withdrawn(id, WAIT).await,
        Some(ApprovalOutcome::TimedOut)
    );
    assert_eq!(last_outcome(&core).await, AuditOutcome::ApprovalTimedOut);
}

#[tokio::test]
async fn cancelling_a_call_withdraws_its_approval() {
    let approver = Arc::new(ScriptedApprover::hanging());
    let core = core_with(approver.clone());
    let agent = core.core.agent.clone();
    let call =
        tokio::spawn(async move { agent.exec(&cx("bridge"), exec_req("web-2", "reboot")).await });
    let requests = approver
        .wait_for_requests(1, WAIT)
        .await
        .expect("the call asks");
    call.abort();
    assert!(call.await.unwrap_err().is_cancelled());
    let withdrawn = approver.wait_withdrawn(requests[0].id, WAIT).await;
    assert_eq!(withdrawn, Some(ApprovalOutcome::Cancelled));
}

#[tokio::test]
async fn deny_rules_and_dangerous_calls_follow_evaluate() {
    let approver = Arc::new(ScriptedApprover::allowing());
    let core = core_with(approver.clone());
    let shadow = FsReadReq {
        host: "staging".into(),
        path: moorline_api::shell::RemotePath::new("/etc/shadow").unwrap(),
        offset_line: 0,
        max_lines: 10,
        cursor: None,
    };
    let denied = core.core.agent.fs_read(&cx("t"), shadow).await;
    assert!(
        matches!(denied, Err(KError::PolicyDenied(ref rule)) if rule.contains("fs_read(/etc/shadow)"))
    );
    let sudo: ExecReq =
        serde_json::from_value(json!({"host": "staging", "command": "id", "sudo": true})).unwrap();
    core.core.agent.exec(&cx("t"), sudo).await.unwrap();
    let asked = approver.requests();
    assert_eq!(asked.len(), 1, "Dangerous asks even in Bypass");
    assert_eq!(
        (asked[0].class, asked[0].grantable),
        (ToolClass::Dangerous, false)
    );
}

#[tokio::test]
async fn tools_work_through_dispatch_like_the_ipc_server_calls_them() {
    let core = FakeCore::builder().build();
    let agent = &*core.core.agent;
    let hosts = dispatch(
        agent,
        &cx("bridge"),
        ToolName::HostsList,
        json!({"tag": "prod"}),
    )
    .await
    .unwrap();
    assert_eq!(hosts.as_array().map(Vec::len), Some(3));
    let ps = dispatch(
        agent,
        &cx("bridge"),
        ToolName::DockerPs,
        json!({"host": "web-1", "all": true}),
    )
    .await
    .unwrap();
    assert_eq!(ps.as_array().map(Vec::len), Some(3));
    let logs = json!({"host": "web-1", "container": "shop-web-1", "tail": 2, "grep": "line 49"});
    let text = dispatch(agent, &cx("bridge"), ToolName::DockerLogs, logs)
        .await
        .unwrap();
    assert_eq!(
        text["text"],
        "shop-web-1 log line 498\nshop-web-1 log line 499"
    );
    let nginx = dispatch(
        agent,
        &cx("bridge"),
        ToolName::ServiceStatus,
        json!({"host": "web-1", "unit": "nginx.service"}),
    )
    .await
    .unwrap();
    assert_eq!(nginx["active"], "active");
    let read = json!({"host": "web-1", "path": "/var/log/app.log", "max_lines": 2});
    let page = dispatch(agent, &cx("bridge"), ToolName::FsRead, read)
        .await
        .unwrap();
    assert_eq!(page["content"].as_str().map(|c| c.lines().count()), Some(2));
    assert!(page["next_cursor"].is_string());
    let audit = dispatch(
        agent,
        &cx("bridge"),
        ToolName::AuditTail,
        json!({"limit": 3}),
    )
    .await
    .unwrap();
    assert_eq!(audit[0]["tool"], "fs_read");
}

#[tokio::test]
async fn agents_close_only_their_own_forwards() {
    let core = FakeCore::builder().build();
    let agent = &*core.core.agent;
    let open = json!({"host": "staging", "kind": {"type": "dynamic", "bind_addr": "127.0.0.1", "bind_port": 0}, "ttl_minutes": 5});
    let id = dispatch(agent, &cx("claude-code"), ToolName::ForwardOpen, open)
        .await
        .unwrap();
    let close = json!({"forward": id});
    let foreign = dispatch(
        agent,
        &cx("claude-desktop"),
        ToolName::ForwardClose,
        close.clone(),
    )
    .await;
    assert!(
        matches!(foreign, Err(KError::PolicyDenied(_))),
        "{foreign:?}"
    );
    dispatch(agent, &cx("claude-code"), ToolName::ForwardClose, close)
        .await
        .unwrap();
    let user_forward = json!({"forward": ids::POSTGRES_TUNNEL});
    let hidden_or_foreign = dispatch(
        agent,
        &cx("claude-code"),
        ToolName::ForwardClose,
        user_forward,
    )
    .await;
    assert!(hidden_or_foreign.is_err());
}
