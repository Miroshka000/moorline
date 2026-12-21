//! Secrets and spoofing on the bridge protocol (docs/security/audit-r2.md, "IPC"):
//!
//! - the agent token reaches no log line on either side, whatever the level, and no error text
//!   or frame quotes a token a bridge presented;
//! - the MCP client name, which a bridge reports about itself, reaches calls and the audit log
//!   without control, bidi or zero-width characters;
//! - `Debug` of a `Hello` frame keeps the token out (open finding I5-06, pinned below).

mod common;
#[path = "../../moorline-agent/tests/security_support/log_capture.rs"]
mod log_capture;

use common::*;
use log_capture::logged;
use moorline_api::KError;
use moorline_api::ipc::{ClientFrame, Hello, IPC_PROTOCOL_VERSION};
use moorline_api::store::AuditLog;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::IpcClient;
use moorline_testkit::FakeCore;
use serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_token_reaches_a_log_line_an_error_or_a_frame() {
    logged();
    let sandbox = Sandbox::new();
    let (token, right) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;

    let wrong = "i5-wrong-token-presented-by-a-bridge";
    std::fs::write(sandbox.config_dir().join("agent.token"), wrong).unwrap();
    let presented = AgentToken::load(sandbox.config_dir()).await.unwrap();
    let refused = IpcClient::connect(&sandbox.endpoint, &presented, &identity("t")).await;
    let error = refused.expect_err("a wrong token is refused");
    assert!(matches!(error, KError::AuthFailed(_)), "{error:?}");
    assert!(!error.to_string().contains(wrong), "{error}");

    let mut raw = Raw::connect(&sandbox.endpoint).await;
    raw.send(&hello(wrong)).await;
    let answer = raw.recv().await.expect("HelloErr");
    assert_eq!(answer["type"], "hello_err");
    assert!(!answer.to_string().contains(wrong), "{answer}");

    // A frame that does not parse, with the right token inside it: the error names the place only.
    let mut garbled = Raw::connect(&sandbox.endpoint).await;
    garbled
        .send_line(&format!(
            "{{\"type\":\"hello\",\"protocol\":\"{right}\",\"token\":\"{right}\"}}"
        ))
        .await;
    assert_eq!(garbled.recv().await, None);

    let client = IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    client.list_tools().await.unwrap();
    client.call("hosts_list", json!({})).await.unwrap();
    assert!(!format!("{client:?} {token:?}").contains(&right));
    drop(client);
    served.shut_down().await;

    let logged = logged();
    assert!(
        logged.contains("a bridge connected"),
        "TRACE logs were captured"
    );
    for secret in [right.as_str(), wrong] {
        assert!(!logged.contains(secret), "a token was logged:\n{logged}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_name_reaches_audit_without_controls_bidi_or_zero_width() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let newest = |entries: Vec<moorline_api::model::AuditEntry>| entries.first().map(|e| e.seq);
    let before = newest(core.audit.tail(1, None).await.unwrap()).unwrap_or(0);
    let spoofing = "claude\u{202e}edoc\n\u{1b}[2J\u{200b}-code\u{0}";
    let client = IpcClient::connect(&sandbox.endpoint, &token, &identity(spoofing))
        .await
        .unwrap();
    client.call("hosts_list", json!({})).await.unwrap();
    drop(client);
    served.shut_down().await;

    let entries = core.audit.tail(10, None).await.unwrap();
    let names: Vec<&str> = entries
        .iter()
        .filter(|e| e.seq > before)
        .map(|e| e.record.client.as_str())
        .collect();
    assert!(!names.is_empty(), "the call was audited");
    for name in names {
        assert_eq!(name, "claudeedoc[2J-code", "{name:?}");
    }
}

#[test]
#[should_panic(expected = "open finding I5-06")]
fn a_hello_frame_prints_without_its_token() {
    let token = "i5-token-in-a-debug-print";
    let hello = Hello {
        protocol: IPC_PROTOCOL_VERSION,
        token: token.to_owned(),
        client: "i5".to_owned(),
        bridge_version: "0".to_owned(),
    };
    let printed = format!("{hello:?} {:?}", ClientFrame::Hello(hello.clone()));
    assert!(
        !printed.contains(token),
        "open finding I5-06: `Debug` of a Hello frame prints the bridge token: {printed}"
    );
}
