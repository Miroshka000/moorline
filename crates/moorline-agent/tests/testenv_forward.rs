//! e2e on the testenv: port forwards through the agent and `moorline-forward`. A `-L` on
//! loopback to nginx opens without a question (Write in `Bypass`), serves the page, carries the
//! agent's name and its TTL, and closes; a `-R` is Dangerous and asks.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored

mod support;

use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_api::model::AuditOutcome;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT};
use serde_json::{Value, json};
use support::{CLIENT, E2e, TARGET_A};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn listed(e2e: &E2e, id: &Value) -> Option<Value> {
    let all = e2e.call(ToolName::ForwardList, json!({})).await.unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == *id)
        .cloned()
}

async fn fetch_page(port: u16) -> std::io::Result<String> {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let request = format!("GET / HTTP/1.0\r\nHost: {NGINX_HOST}\r\n\r\n");
    stream.write_all(request.as_bytes()).await?;
    let mut page = String::new();
    stream.read_to_string(&mut page).await?;
    Ok(page)
}

/// A `-L` on loopback to nginx: listed with the agent's name and its TTL, serves the page;
/// returns its id and port.
async fn a_local_forward_serves_nginx(e2e: &E2e) -> (Value, u16) {
    let local = json!({"type": "local", "bind_addr": "127.0.0.1", "bind_port": 0, "target_host": NGINX_HOST, "target_port": NGINX_PORT});
    let open = json!({"host": TARGET_A, "kind": local, "ttl_minutes": 5});
    let id = e2e.call(ToolName::ForwardOpen, open).await.unwrap();
    let info = listed(e2e, &id).await.expect("the forward is listed");
    assert_eq!(info["spec"]["created_by"], CLIENT, "{info}");
    assert!(info["spec"]["expires_at"].is_string(), "{info}");
    assert_eq!(info["state"]["state"], "listening", "{info}");
    let port = u16::try_from(info["state"]["bound_port"].as_u64().unwrap()).unwrap();
    let page = fetch_page(port).await.unwrap();
    assert!(page.contains(NGINX_MARKER), "{page}");
    (id, port)
}

async fn closing_it_stops_the_listener(e2e: &E2e, id: &Value, port: u16) {
    e2e.call(ToolName::ForwardClose, json!({"forward": id}))
        .await
        .unwrap();
    let after = listed(e2e, id).await;
    let stopped = after
        .as_ref()
        .is_none_or(|info| info["state"]["state"] == "stopped");
    assert!(stopped, "{after:?}");
    assert!(fetch_page(port).await.is_err(), "the listener is gone");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs testenv"]
async fn an_agent_forward_serves_nginx_and_closes() {
    let e2e = E2e::start(ScriptedApprover::denying()).await;
    let (id, port) = a_local_forward_serves_nginx(&e2e).await;
    closing_it_stops_the_listener(&e2e, &id, port).await;

    let remote = json!({"type": "remote", "bind_addr": "127.0.0.1", "bind_port": 0, "target_host": "127.0.0.1", "target_port": 9});
    let open = json!({"host": TARGET_A, "kind": remote});
    let refused = e2e.call(ToolName::ForwardOpen, open).await;
    assert!(matches!(refused, Err(KError::UserDenied)), "{refused:?}");
    let asked = e2e.approver.requests();
    assert_eq!(asked.len(), 1, "only the -R asked: {asked:?}");
    let records = e2e.audit_records().await;
    let outcomes: Vec<(&str, &AuditOutcome)> = records
        .iter()
        .filter(|r| r.tool != "forward_list")
        .map(|r| (r.tool.as_str(), &r.outcome))
        .collect();
    assert_eq!(
        outcomes,
        [
            ("forward_open", &AuditOutcome::Ok),
            ("forward_close", &AuditOutcome::Ok),
            ("forward_open", &AuditOutcome::DeniedByUser),
        ]
    );
}
