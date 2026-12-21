//! Secrets and spoofing on the bridge protocol (docs/security/audit-r2.md, "IPC"):
//!
//! - the agent token reaches no log line on either side, whatever the level, and no error text
//!   or frame quotes a token a bridge presented;
//! - the MCP client name, which a bridge reports about itself, reaches calls and the audit log
//!   without control, bidi or zero-width characters.

mod common;

use common::*;
use moorline_api::KError;
use moorline_api::store::AuditLog;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::IpcClient;
use moorline_testkit::FakeCore;
use serde_json::json;
use std::io;
use std::sync::{Arc, Mutex, OnceLock};
use tracing_subscriber::fmt::MakeWriter;

/// Everything every test of this binary logs, at TRACE, from every thread.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Captured {
    type Writer = Captured;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

fn logs() -> &'static Captured {
    static LOGS: OnceLock<Captured> = OnceLock::new();
    LOGS.get_or_init(|| {
        let captured = Captured::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(captured.clone())
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("one global subscriber");
        captured
    })
}

fn logged() -> String {
    String::from_utf8_lossy(&logs().0.lock().unwrap()).into_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_token_reaches_a_log_line_an_error_or_a_frame() {
    logs();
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
