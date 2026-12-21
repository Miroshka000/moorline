//! The agent tools on the real backends, called the way the MCP bridge calls them (`dispatch`),
//! on a host in `Ask` mode with the window's approver allowing what it is asked.

use super::path_text;
use crate::support::servers::{add_host, add_key, testenv, trust, wait_done};
use crate::support::{Rig, cx};
use moorline_api::agent::{ToolName, dispatch};
use moorline_api::core::Core;
use moorline_api::ids::TransferId;
use moorline_api::store::AuditVerification;
use moorline_testkit::env::{APP_LOG, DOCKER_CONTAINER, Server};
use serde_json::{Value, json};

async fn call(core: &Core, tool: ToolName, params: Value) -> Value {
    dispatch(&*core.agent, &cx(), tool, params)
        .await
        .unwrap_or_else(|error| panic!("{tool}: {error:?}"))
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn agent_tools_run_on_the_real_backends() {
    let env = testenv().await;
    let (_rig, core) = Rig::unlocked().await;
    let key = add_key(&core, &env).await;
    let host = add_host(&core, &env, Server::TargetA, key).await;
    trust(&core, &env, &host, Server::TargetA).await;
    let id = host.id.to_string();

    let status = call(&core, ToolName::HostStatus, json!({ "host": id })).await;
    assert_eq!(status["docker_available"], json!(true), "{status}");
    let exec = call(
        &core,
        ToolName::Exec,
        json!({ "host": id, "command": "uname -s" }),
    )
    .await;
    assert_eq!(
        (&exec["type"], &exec["stdout"]),
        (&json!("done"), &json!("Linux\n"))
    );
    let containers = call(&core, ToolName::DockerPs, json!({ "host": id })).await;
    assert!(
        containers.to_string().contains(DOCKER_CONTAINER),
        "{containers}"
    );
    let read = json!({ "host": id, "path": APP_LOG, "max_lines": 3 });
    let read = call(&core, ToolName::FsRead, read).await;
    assert_eq!(read["content"].as_str().map(|c| c.lines().count()), Some(3));
    assert!(read["next_cursor"].is_string(), "{read}");

    download(&core, &id).await;
    let tail = core.audit.tail(20, None).await.unwrap();
    for tool in [
        "host_status",
        "exec",
        "docker_ps",
        "fs_read",
        "transfer",
        "transfer_status",
    ] {
        assert!(tail.iter().any(|e| e.record.tool == tool), "{tool} audited");
    }
    let verified = core.audit.verify().await.unwrap();
    assert!(
        matches!(verified, AuditVerification::Intact { .. }),
        "{verified:?}"
    );
}

/// `transfer` of the app log to this machine, on the engine's own connections.
async fn download(core: &Core, host: &str) {
    let downloads = tempfile::tempdir().unwrap();
    let target = downloads.path().join("app.log");
    let spec = json!({
        "source": { "type": "remote", "host": host, "path": APP_LOG },
        "destination": { "type": "local", "path": path_text(&target) },
        "verify": true,
    });
    let transfer: TransferId =
        serde_json::from_value(call(core, ToolName::Transfer, spec).await).expect("a transfer id");
    wait_done(core, transfer).await;
    let status = call(
        core,
        ToolName::TransferStatus,
        json!({ "transfer": transfer }),
    )
    .await;
    assert_eq!(status["state"]["state"], json!("done"), "{status}");
    let log = std::fs::read_to_string(&target).unwrap();
    assert_eq!(log.lines().count(), 500);
}
