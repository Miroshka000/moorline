//! The agent service in the `Core` works on the same vault as the window, and in headless mode
//! nobody is asked, whatever approver the config carries.

use crate::support::net::closed_port;
use crate::support::{Rig, cx, unique};
use moorline_api::KError;
use moorline_api::agent::{AgentMode, ToolName, dispatch};
use moorline_api::core::Core;
use moorline_api::model::Host;
use moorline_api::store::AuditVerification;
use moorline_testkit::fixtures::new_host;
use serde_json::json;

async fn save(core: &Core, label: &str, port: u16, mode: AgentMode) -> Host {
    let mut host = new_host(label, "127.0.0.1");
    host.port = port;
    host.agent_mode = mode;
    core.hosts.upsert_host(host.clone()).await.unwrap();
    host
}

#[tokio::test]
async fn the_agent_sees_the_users_hosts_and_audits_its_calls() {
    let (_rig, core) = Rig::unlocked().await;
    save(&core, "web-1", 22, AgentMode::Ask).await;
    save(&core, "payroll-db", 22, AgentMode::Hidden).await;
    let listed = dispatch(&*core.agent, &cx(), ToolName::HostsList, json!({}))
        .await
        .unwrap();
    let labels: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|host| host["label"].as_str())
        .collect();
    assert_eq!(labels, ["web-1"], "a hidden host does not exist for agents");

    let tail = core.audit.tail(10, None).await.unwrap();
    assert!(
        tail.iter()
            .any(|e| e.record.tool == "hosts_list" && e.record.client == "i1-test"),
        "{tail:?}"
    );
    assert!(matches!(
        core.audit.verify().await.unwrap(),
        AuditVerification::Intact { entries } if entries >= 1
    ));
}

#[tokio::test]
async fn headless_refuses_approvals_whatever_approver_the_config_carries() {
    let (rig, core) = Rig::unlocked().await;
    // Nothing listens there: an approved call fails to connect, a refused one never tries.
    let host = save(&core, "web-1", closed_port(), AgentMode::Ask).await;
    drop(core);
    let touch = json!({
        "host": host.id.to_string(),
        "command": format!("touch /tmp/{}", unique("headless")),
    });

    let headless = rig.open_headless().await;
    let refused = dispatch(&*headless.agent, &cx(), ToolName::Exec, touch.clone()).await;
    assert!(matches!(refused, Err(KError::UserDenied)), "{refused:?}");
    assert!(
        rig.approver.requests().is_empty(),
        "headless never asks the app's approver"
    );
    drop(headless);

    let window = rig.open().await;
    let approved = dispatch(&*window.agent, &cx(), ToolName::Exec, touch).await;
    assert!(!matches!(approved, Err(KError::UserDenied)), "{approved:?}");
    assert_eq!(
        rig.approver.requests().len(),
        1,
        "the window's approver is asked"
    );
}
