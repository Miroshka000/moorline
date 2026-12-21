use super::rig::{Rig, WAIT};
use moorline_api::KError;
use moorline_api::agent::{AgentMode, ApprovalDecision, AskReason, ToolClass, ToolName};
use moorline_api::model::AuditOutcome;
use moorline_testkit::fixtures::{ids, new_host};
use moorline_testkit::{ApprovalStep, CannedOutput, ScriptedApprover};
use serde_json::{Value, json};
use std::time::Duration;

const STATUS: &str = "@os\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\n@kernel\nLinux 6.12\n\
@uptime\n100.5 50\n@load\n0.1 0.2 0.3 1/2 3\n@cpus\n2\n@mem\nMemTotal: 2048 kB\n\
MemAvailable: 1024 kB\n@df\n@docker\n/usr/bin/docker\n@systemd\n/usr/bin/systemctl\n@end\n";

#[tokio::test]
async fn hidden_hosts_do_not_exist_and_labels_resolve_only_when_unique() {
    let rig = Rig::new();
    let hosts = rig.call("t", ToolName::HostsList, json!({})).await.unwrap();
    let labels: Vec<&str> = hosts
        .as_array()
        .unwrap()
        .iter()
        .map(|h| h["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels.len(), 5);
    assert!(!labels.contains(&"backup"), "{labels:?}");
    let filter = json!({"tag": "prod", "query": "WEB"});
    let prod = rig.call("t", ToolName::HostsList, filter).await.unwrap();
    assert_eq!(prod.as_array().map(Vec::len), Some(2));

    let hidden = rig
        .call("t", ToolName::HostStatus, json!({"host": "backup"}))
        .await;
    assert!(matches!(hidden, Err(KError::NotFound(_))), "{hidden:?}");
    let hidden_by_id = json!({"host": ids::BACKUP.to_string()});
    let hidden_by_id = rig.call("t", ToolName::HostStatus, hidden_by_id).await;
    assert!(matches!(hidden_by_id, Err(KError::NotFound(_))));
    assert!(matches!(
        rig.last_outcome().await,
        AuditOutcome::Error { .. }
    ));

    let mut twin = new_host("web-1", "10.9.9.9");
    twin.agent_mode = AgentMode::Ask;
    rig.fake.core.hosts.upsert_host(twin).await.unwrap();
    let mut hidden_twin = new_host("staging", "10.9.9.8");
    hidden_twin.agent_mode = AgentMode::Hidden;
    rig.fake.core.hosts.upsert_host(hidden_twin).await.unwrap();
    let ambiguous = rig
        .call("t", ToolName::HostStatus, json!({"host": "web-1"}))
        .await;
    assert!(
        matches!(ambiguous, Err(KError::Ambiguous { ref candidates, .. }) if candidates.len() == 2),
        "{ambiguous:?}"
    );
    rig.answer(&crate::hosts::status_words(), CannedOutput::stdout(STATUS));
    let by_id = json!({"host": ids::WEB_1.to_string().to_uppercase()});
    let status = rig.call("t", ToolName::HostStatus, by_id).await.unwrap();
    assert_eq!(status["host"]["label"], "web-1");
    assert_eq!(status["os"], "Debian GNU/Linux 13 (trixie)");
    assert_eq!(status["docker_available"], true);
    let staging = rig
        .call("t", ToolName::HostStatus, json!({"host": "staging"}))
        .await;
    assert!(
        staging.is_ok(),
        "a hidden twin is no candidate: {staging:?}"
    );
}

#[tokio::test]
async fn read_only_hosts_run_reads_and_refuse_changes_with_an_audit_record() {
    let rig = Rig::new();
    let touch = json!({"host": "db-1", "command": "touch /tmp/x"});
    let refused = rig.call("t", ToolName::Exec, touch).await;
    assert!(
        matches!(refused, Err(KError::PolicyDenied(_))),
        "{refused:?}"
    );
    let record = rig.last_audit().await.record;
    assert_eq!(record.outcome, AuditOutcome::DeniedByPolicy);
    assert_eq!(record.tool, "exec");
    assert_eq!(record.hosts, [ids::DB_1]);

    let uptime = json!({"host": "db-1", "command": "uptime"});
    let done = rig.call("t", ToolName::Exec, uptime).await.unwrap();
    assert_eq!(done["type"], "done");
    assert!(done["stdout"].as_str().unwrap().contains("load average"));
    assert!(
        rig.approver.requests().is_empty(),
        "a Read command never asks"
    );
}

#[tokio::test]
async fn output_and_audit_are_redacted() {
    let rig = Rig::new();
    let secret = "aws_access_key_id=AKIAABCDEFGHIJKLMNOP\nDB_PASSWORD=hunter2\n";
    rig.fake
        .exec
        .set(None, "cat /srv/app/.env", CannedOutput::stdout(secret));
    let exec = json!({"host": "staging", "command": "cat /srv/app/.env"});
    let done = rig.call("t", ToolName::Exec, exec).await.unwrap();
    let stdout = done["stdout"].as_str().unwrap();
    assert!(
        !stdout.contains("AKIA") && !stdout.contains("hunter2"),
        "{stdout}"
    );
    assert!(stdout.contains("«redacted»"));

    let login = json!({"host": "staging", "command": "mysql --password=hunter2 -e 'select 1'"});
    rig.call("t", ToolName::Exec, login).await.unwrap();
    let args = rig.last_audit().await.record.args_summary;
    assert!(
        !args.contains("hunter2") && args.contains("«redacted»"),
        "{args}"
    );
}

#[tokio::test]
async fn long_commands_become_jobs_of_their_client() {
    let rig = Rig::new();
    let exec = json!({"host": "staging", "command": "sleep 1", "background_after_secs": 0});
    let started = rig.call("claude-code", ToolName::Exec, exec).await.unwrap();
    assert_eq!(started["type"], "background");
    let job = started["job"].clone();
    let foreign = rig
        .call("claude-ai", ToolName::JobStatus, json!({"job": job}))
        .await;
    assert!(matches!(foreign, Err(KError::NotFound(_))), "{foreign:?}");
    let status = wait_job(&rig, "claude-code", &job).await;
    assert_eq!(status["result"]["exit_code"], 0);

    let echo = json!({"host": "staging", "command": "echo hello", "background_after_secs": 0});
    let job = rig.call("claude-code", ToolName::Exec, echo).await.unwrap()["job"].clone();
    let status = wait_job(&rig, "claude-code", &job).await;
    assert_eq!(status["stdout"], "hello\n");
    let again = json!({"job": job, "stdout_from": status["stdout_next"]});
    let again = rig
        .call("claude-code", ToolName::JobStatus, again)
        .await
        .unwrap();
    assert_eq!(again["stdout"], "");
}

#[tokio::test]
async fn cancelling_a_job_kills_it() {
    let rig = Rig::new();
    let exec = json!({"host": "staging", "command": "sleep 600", "background_after_secs": 0});
    let job = rig.call("c", ToolName::Exec, exec).await.unwrap()["job"].clone();
    let foreign = rig
        .call("other", ToolName::JobCancel, json!({"job": job}))
        .await;
    assert!(matches!(foreign, Err(KError::NotFound(_))));
    rig.call("c", ToolName::JobCancel, json!({"job": job}))
        .await
        .unwrap();
    let status = wait_job(&rig, "c", &job).await;
    assert_eq!(status["result"]["signal"], "cancelled");
}

#[tokio::test]
async fn a_dangerous_command_asks_even_in_bypass_without_a_grant() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let sudo = json!({"host": "staging", "command": "id", "sudo": true});
    rig.call("t", ToolName::Exec, sudo).await.unwrap();
    let reboot = json!({"host": "staging", "command": "uptime; reboot"});
    rig.call("t", ToolName::Exec, reboot).await.unwrap();
    let asked = rig.approver.requests();
    assert_eq!(asked.len(), 2);
    for request in &asked {
        assert_eq!(request.class, ToolClass::Dangerous);
        assert!(!request.grantable);
        assert_eq!(request.reasons, [AskReason::Dangerous]);
    }
    assert!(
        asked[0].detail.contains("as root: sudo -n"),
        "{}",
        asked[0].detail
    );
    assert_eq!(rig.last_outcome().await, AuditOutcome::ApprovedByUser);
}

#[tokio::test]
async fn a_slow_answer_inside_the_timeout_still_runs_the_call() {
    let approver = ScriptedApprover::denying();
    let allow = ApprovalDecision::AllowOnce;
    approver.push(ApprovalStep::After(Duration::from_millis(200), allow));
    let rig = Rig::with(approver);
    let echo = json!({"host": "web-2", "command": "echo ok"});
    let done = rig.call("t", ToolName::Exec, echo).await.unwrap();
    assert_eq!(done["stdout"], "ok\n");
}

/// Polls `job_status` until the job has ended.
pub async fn wait_job(rig: &Rig, client: &str, job: &Value) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let status = rig
            .call(client, ToolName::JobStatus, json!({"job": job}))
            .await
            .unwrap();
        if status["running"] == false {
            return status;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "the job did not end"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
