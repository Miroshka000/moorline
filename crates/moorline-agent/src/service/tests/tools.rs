use super::hosts_exec::wait_job;
use super::rig::Rig;
use crate::service::merged;
use crate::system::UNIT_PROPERTIES;
use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_testkit::fixtures::ids;
use moorline_testkit::{CannedOutput, ScriptedApprover};
use serde_json::json;

const PS: &str = r#"{"ID":"3f2a9c01b7d4","Image":"testenv/busybox:1","Labels":"com.docker.compose.project=demo","Names":"demo-web-1","Ports":"","State":"running","Status":"Up 3 minutes"}"#;

const SHOW: &str = "Id=nginx.service\nLoadState=loaded\nActiveState=active\nSubState=running\n\
UnitFileState=enabled\nMainPID=101\nActiveEnterTimestamp=Sun 2026-12-20 10:00:00 UTC\n";

#[tokio::test]
async fn docker_lists_and_logs_come_from_the_cli() {
    let rig = Rig::new();
    rig.answer(
        &["docker", "ps", "--format", "{{json .}}", "--all"],
        CannedOutput::stdout(PS),
    );
    let ps = rig
        .call(
            "t",
            ToolName::DockerPs,
            json!({"host": "web-1", "all": true}),
        )
        .await
        .unwrap();
    assert_eq!(ps[0]["name"], "demo-web-1");
    assert_eq!(ps[0]["compose_project"], "demo");

    let logs = merged(&["docker", "logs", "--tail", "10000", "--", "ticker"]);
    let logs: Vec<&str> = logs.iter().map(String::as_str).collect();
    let lines: String = (1..=50).map(|n| format!("tick {n}\n")).collect();
    rig.answer(&logs, CannedOutput::stdout(lines));
    let req = json!({"host": "web-1", "container": "ticker", "tail": 2, "grep": "tick 4"});
    let text = rig.call("t", ToolName::DockerLogs, req).await.unwrap();
    assert_eq!(text["text"], "tick 48\ntick 49");
    let missing = rig
        .call("t", ToolName::DockerImages, json!({"host": "web-1"}))
        .await;
    assert!(
        matches!(missing, Err(KError::Unsupported(_))),
        "{missing:?}"
    );
}

#[tokio::test]
async fn units_report_their_state_and_recent_log() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let show = [
        "systemctl",
        "show",
        "--no-pager",
        UNIT_PROPERTIES,
        "nginx.service",
    ];
    rig.answer(&show, CannedOutput::stdout(SHOW));
    let journal = [
        "journalctl",
        "--quiet",
        "--no-pager",
        "-o",
        "short-iso",
        "-n",
        "10",
        "-u",
        "nginx.service",
    ];
    rig.answer(&journal, CannedOutput::stdout("GET / 200\n"));
    let status = rig
        .call(
            "t",
            ToolName::ServiceStatus,
            json!({"host": "web-1", "unit": "nginx.service"}),
        )
        .await
        .unwrap();
    assert_eq!(
        (status["active"].as_str(), status["main_pid"].as_u64()),
        (Some("active"), Some(101))
    );
    assert_eq!(status["recent_log"], "GET / 200");

    let stop = ["systemctl", "--no-ask-password", "stop", "nginx.service"];
    rig.answer(&stop, CannedOutput::stdout(""));
    let req = json!({"host": "web-1", "unit": "nginx.service", "action": "stop"});
    rig.call("t", ToolName::ServiceAction, req).await.unwrap();
    let asked = rig.approver.requests();
    assert_eq!(asked.len(), 1, "stop is Dangerous");
    assert_eq!(asked[0].detail, "systemctl stop nginx.service");
}

#[tokio::test]
async fn log_files_are_tailed_and_grepped_over_sftp() {
    let rig = Rig::new();
    let tail = json!({"host": "web-1", "source": {"source": "file", "path": "/var/log/app.log"}, "lines": 2});
    let text = rig.call("t", ToolName::Logs, tail).await.unwrap();
    let lines: Vec<&str> = text["text"].as_str().unwrap().lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].contains("request 300 handled"), "{lines:?}");
    assert_eq!(text["truncated"], true);
    let errors = json!({"host": "web-1", "source": {"source": "file", "path": "/var/log/app.log"}, "lines": 3, "grep": "ERROR"});
    let text = rig.call("t", ToolName::Logs, errors).await.unwrap();
    let found: Vec<&str> = text["text"].as_str().unwrap().lines().collect();
    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|l| l.contains("ERROR")));
    assert!(found[2].contains("request 300 handled"));

    let journal = [
        "journalctl",
        "--quiet",
        "--no-pager",
        "-o",
        "short-iso",
        "-n",
        "200",
    ];
    rig.answer(&journal, CannedOutput::stdout("a\nb\n"));
    let req = json!({"host": "web-1", "source": {"source": "journal"}});
    let text = rig.call("t", ToolName::Logs, req).await.unwrap();
    assert_eq!(text["text"], "a\nb");
}

#[tokio::test]
async fn an_image_goes_from_host_to_host_through_a_pipe() {
    let rig = Rig::new();
    rig.answer(
        &["docker", "save", "--", "app:1"],
        CannedOutput::stdout("tar"),
    );
    rig.answer(
        &["docker", "load"],
        CannedOutput::stdout("Loaded image: app:1\n"),
    );
    let req = json!({"from": "web-1", "to": "staging", "image": "app:1"});
    let job = rig
        .call("claude-code", ToolName::DockerImageTransfer, req)
        .await
        .unwrap();
    let status = wait_job(&rig, "claude-code", &job).await;
    assert_eq!(status["stdout"], "Loaded image: app:1\n");
    assert_eq!(status["result"]["exit_code"], 0);
    let records = rig.fake.core.audit.tail(10, None).await.unwrap();
    let record = records
        .iter()
        .find(|e| e.record.tool == "docker_image_transfer")
        .expect("audited");
    assert_eq!(record.record.hosts, [ids::WEB_1, ids::STAGING]);
}

#[tokio::test]
async fn agents_close_only_their_own_forwards() {
    let rig = Rig::new();
    let open = json!({"host": "staging", "kind": {"type": "dynamic", "bind_addr": "127.0.0.1", "bind_port": 0}, "ttl_minutes": 5});
    let id = rig
        .call("claude-code", ToolName::ForwardOpen, open)
        .await
        .unwrap();
    let listed = rig
        .call("claude-code", ToolName::ForwardList, json!({}))
        .await
        .unwrap();
    let mine = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == id)
        .expect("listed");
    assert_eq!(mine["spec"]["created_by"], "claude-code");
    assert!(mine["spec"]["expires_at"].is_string());
    let close = json!({"forward": id});
    let foreign = rig
        .call("claude-desktop", ToolName::ForwardClose, close.clone())
        .await;
    assert!(
        matches!(foreign, Err(KError::PolicyDenied(_))),
        "{foreign:?}"
    );
    assert_eq!(rig.last_outcome().await, AuditOutcome::DeniedByPolicy);
    rig.call("claude-code", ToolName::ForwardClose, close)
        .await
        .unwrap();
    let user_forward = json!({"forward": ids::POSTGRES_TUNNEL});
    let refused = rig
        .call("claude-code", ToolName::ForwardClose, user_forward)
        .await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn the_audit_tail_leaves_out_hidden_hosts() {
    let rig = Rig::new();
    let secret = NewAuditEntry {
        at: chrono::Utc::now(),
        client: "claude-code".into(),
        tool: "exec".into(),
        hosts: vec![ids::BACKUP],
        args_summary: "backup job".into(),
        outcome: AuditOutcome::Ok,
    };
    rig.fake.core.audit.append(secret).await.unwrap();
    let tail = rig
        .call("t", ToolName::AuditTail, json!({"limit": 10}))
        .await
        .unwrap();
    let entries = tail.as_array().unwrap();
    assert!(!entries.is_empty());
    assert!(entries.iter().all(|e| e["args_summary"] != "backup job"));
    assert_eq!(rig.last_audit().await.record.tool, "audit_tail");
}
