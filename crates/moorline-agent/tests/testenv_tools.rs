//! e2e on the testenv: docker, the systemd stub, logs, files and commands through the real agent.
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored

mod support;

use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_api::model::AuditOutcome;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::env::{
    ACTIVE_UNIT, APP_LOG, COMPOSE_DIR, DOCKER_CONTAINER, DOCKER_IMAGE, INACTIVE_UNIT,
};
use serde_json::{Value, json};
use support::{E2e, TARGET_A};

fn lines(text: &Value) -> Vec<String> {
    text["text"]
        .as_str()
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn docker_ps_logs_and_images_on_target_a() {
    let e2e = E2e::start(ScriptedApprover::denying()).await;
    let ps = e2e
        .call(ToolName::DockerPs, json!({"host": TARGET_A, "all": true}))
        .await
        .unwrap();
    let ticker = ps
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == DOCKER_CONTAINER)
        .unwrap_or_else(|| panic!("no {DOCKER_CONTAINER} in {ps}"));
    assert_eq!(ticker["state"], "running");
    assert_eq!(ticker["image"], DOCKER_IMAGE);

    let tail = json!({"host": TARGET_A, "container": DOCKER_CONTAINER, "tail": 3});
    let tail = e2e.call(ToolName::DockerLogs, tail).await.unwrap();
    let ticks = lines(&tail);
    assert_eq!(ticks.len(), 3, "{tail}");
    assert!(ticks.iter().all(|l| l.starts_with("tick ")), "{ticks:?}");

    let grep = json!({"host": TARGET_A, "container": DOCKER_CONTAINER, "tail": 4, "grep": "tick 1", "since": "1d"});
    let grep = e2e.call(ToolName::DockerLogs, grep).await.unwrap();
    let found = lines(&grep);
    assert!(!found.is_empty() && found.len() <= 4, "{grep}");
    assert!(found.iter().all(|l| l.contains("tick 1")), "{found:?}");

    let images = e2e
        .call(ToolName::DockerImages, json!({"host": TARGET_A}))
        .await
        .unwrap();
    let (repository, tag) = DOCKER_IMAGE.split_once(':').unwrap();
    assert!(
        images
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["repository"] == repository && i["tag"] == tag),
        "{images}"
    );
    let compose = json!({"host": TARGET_A, "project_dir": COMPOSE_DIR, "action": "config"});
    let compose = e2e.call(ToolName::DockerCompose, compose).await.unwrap();
    assert_eq!(
        (compose["type"].as_str(), compose["exit_code"].as_i64()),
        (Some("done"), Some(0)),
        "{compose}"
    );
    assert!(
        compose["stdout"].as_str().unwrap().contains("compose-demo"),
        "{compose}"
    );
    assert!(e2e.approver.requests().is_empty(), "only reads here");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn service_status_and_logs_on_target_a() {
    let e2e = E2e::start(ScriptedApprover::denying()).await;
    let nginx = json!({"host": TARGET_A, "unit": ACTIVE_UNIT});
    let nginx = e2e.call(ToolName::ServiceStatus, nginx).await.unwrap();
    assert_eq!(nginx["unit"], ACTIVE_UNIT);
    assert_eq!(
        (nginx["active"].as_str(), nginx["sub"].as_str()),
        (Some("active"), Some("running")),
        "{nginx}"
    );
    assert_eq!(nginx["enabled"], "enabled");
    assert!(nginx["main_pid"].as_u64().is_some(), "{nginx}");
    assert!(!nginx["recent_log"].as_str().unwrap().is_empty(), "{nginx}");
    let app = json!({"host": TARGET_A, "unit": INACTIVE_UNIT});
    let app = e2e.call(ToolName::ServiceStatus, app).await.unwrap();
    assert_eq!(app["active"], "inactive");
    assert!(app["main_pid"].is_null());
    let missing = json!({"host": TARGET_A, "unit": "p6-missing.service"});
    let missing = e2e.call(ToolName::ServiceStatus, missing).await;
    assert!(matches!(missing, Err(KError::NotFound(_))), "{missing:?}");

    let journal =
        json!({"host": TARGET_A, "source": {"source": "journal", "unit": ACTIVE_UNIT}, "lines": 2});
    let journal = e2e.call(ToolName::Logs, journal).await.unwrap();
    assert_eq!(lines(&journal).len(), 2, "{journal}");
    let file = json!({"host": TARGET_A, "source": {"source": "file", "path": APP_LOG}, "lines": 3});
    let file = e2e.call(ToolName::Logs, file).await.unwrap();
    let last = lines(&file);
    assert_eq!(last.len(), 3);
    assert!(last[2].contains("request 500 handled"), "{last:?}");
    let grep = json!({"host": TARGET_A, "source": {"source": "file", "path": APP_LOG}, "lines": 5, "grep": "request 42"});
    let grep = e2e.call(ToolName::Logs, grep).await.unwrap();
    let found = lines(&grep);
    assert_eq!(found.len(), 5);
    assert!(found[4].contains("request 429 handled"), "{found:?}");
    let records = e2e.fake.core.audit.tail(20, None).await.unwrap();
    let ours: Vec<_> = records
        .iter()
        .filter(|r| r.record.client == "e2e")
        .collect();
    assert!(
        ours.iter()
            .any(|r| r.record.tool == "logs" && r.record.outcome == AuditOutcome::Ok)
    );
    assert!(ours.iter().any(|r| r.record.tool == "service_status"
        && matches!(r.record.outcome, AuditOutcome::Error { .. })));
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn host_status_files_and_commands_on_target_a() {
    let e2e = E2e::start(ScriptedApprover::denying()).await;
    let status = e2e
        .call(ToolName::HostStatus, json!({"host": TARGET_A}))
        .await
        .unwrap();
    assert!(
        status["os"].as_str().unwrap().contains("Debian"),
        "{status}"
    );
    assert_eq!(status["docker_available"], true);
    assert_eq!(status["systemd_available"], true);
    assert!(status["mem_total_mb"].as_u64().unwrap() > 0, "{status}");
    assert!(status["cpu_count"].as_u64().unwrap() > 0, "{status}");

    let listing = json!({"host": TARGET_A, "path": "/var/log/app"});
    let listing = e2e.call(ToolName::FsList, listing).await.unwrap();
    assert_eq!(listing["entries"][0]["name"], "app.log", "{listing}");
    let read = json!({"host": TARGET_A, "path": APP_LOG, "max_lines": 2});
    let page = e2e.call(ToolName::FsRead, read).await.unwrap();
    assert_eq!(page["content"].as_str().unwrap().lines().count(), 2);
    let next =
        json!({"host": TARGET_A, "path": APP_LOG, "max_lines": 1, "cursor": page["next_cursor"]});
    let next = e2e.call(ToolName::FsRead, next).await.unwrap();
    assert!(
        next["content"]
            .as_str()
            .unwrap()
            .contains("request 3 handled"),
        "{next}"
    );

    let uname = json!({"host": TARGET_A, "command": "uname -s"});
    let uname = e2e.call(ToolName::Exec, uname).await.unwrap();
    assert_eq!(uname["stdout"], "Linux\n");
    let cwd = json!({"host": TARGET_A, "command": "pwd", "cwd": "/var/log"});
    let cwd = e2e.call(ToolName::Exec, cwd).await.unwrap();
    assert_eq!(cwd["stdout"], "/var/log\n");
    let stdin = json!({"host": TARGET_A, "command": "cat", "stdin": "piped in\n"});
    let stdin = e2e.call(ToolName::Exec, stdin).await.unwrap();
    assert_eq!(stdin["stdout"], "piped in\n");
    let root = json!({"host": TARGET_A, "command": "id -un", "sudo": true});
    let root = e2e.call(ToolName::Exec, root).await;
    assert!(
        matches!(root, Err(KError::UserDenied)),
        "sudo asks: {root:?}"
    );

    let slow = json!({"host": TARGET_A, "command": "echo start; sleep 2; echo end", "background_after_secs": 0});
    let job = e2e.call(ToolName::Exec, slow).await.unwrap();
    assert_eq!(job["type"], "background");
    let done = e2e
        .wait_job(&job["job"], std::time::Duration::from_secs(60))
        .await;
    assert_eq!(done["stdout"], "start\nend\n");
    assert_eq!(done["result"]["exit_code"], 0);
}
