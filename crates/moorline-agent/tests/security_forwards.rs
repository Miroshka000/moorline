//! Agent port forwards (docs/security/audit-r2.md, "Forwards"): only a local or SOCKS listener on
//! loopback opens without a question, however the address is spelled; every `-R` asks; agent
//! forwards always expire within the cap; an agent closes only the forwards it opened.

mod security_support;

use chrono::Utc;
use moorline_api::KError;
use moorline_api::agent::{MAX_FORWARD_TTL_MINUTES, ToolName};
use moorline_api::forward::ForwardManager;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::fixtures::ids::POSTGRES_TUNNEL;
use security_support::{CLIENT, Rig};
use serde_json::{Value, json};

/// Spellings of loopback that both the policy and the listener read as loopback.
const LOOPBACK: &[&str] = &[
    "127.0.0.1",
    "127.0.0.2",
    "127.255.255.254",
    "localhost",
    "LocalHost",
    "::1",
    "[::1]",
    "[127.0.0.1]",
];

/// Addresses others can reach, and spellings that look like loopback but are not read as it.
const NOT_LOOPBACK: &[&str] = &[
    "",
    "*",
    "0.0.0.0",
    "::",
    "[::]",
    "10.0.0.1",
    "192.168.1.5",
    "::ffff:127.0.0.1",
    "127.1",
    "0177.0.0.1",
    "2130706433",
    "localhost.",
    "localhost.localdomain",
    " 127.0.0.1",
    "127.0.0.1 ",
    "127.0.0.1:22",
    "example.com",
];

fn local(bind_addr: &str) -> Value {
    json!({"host": "web-1", "kind": {"type": "local", "bind_addr": bind_addr, "bind_port": 0, "target_host": "db", "target_port": 5432}})
}

fn socks(bind_addr: &str) -> Value {
    json!({"host": "web-1", "kind": {"type": "dynamic", "bind_addr": bind_addr, "bind_port": 0}})
}

fn remote(bind_addr: &str) -> Value {
    json!({"host": "web-1", "kind": {"type": "remote", "bind_addr": bind_addr, "bind_port": 9000, "target_host": "localhost", "target_port": 3000}})
}

#[tokio::test]
async fn only_loopback_listeners_open_without_a_question() {
    // `web-1` runs Write calls on its own and asks for Dangerous ones; the approver says no.
    let rig = Rig::new(ScriptedApprover::denying());
    for addr in LOOPBACK {
        for request in [local(addr), socks(addr)] {
            let opened = rig.call(ToolName::ForwardOpen, request.clone()).await;
            assert!(opened.is_ok(), "{request}: {opened:?}");
        }
    }
    assert!(rig.approver.requests().is_empty(), "loopback asked");
    for addr in NOT_LOOPBACK.iter().chain(LOOPBACK) {
        let requests = [local(addr), socks(addr), remote(addr)];
        let requests = if LOOPBACK.contains(addr) {
            vec![remote(addr)]
        } else {
            requests.to_vec()
        };
        for request in requests {
            let asked = rig.approver.requests().len();
            let refused = rig.call(ToolName::ForwardOpen, request.clone()).await;
            assert!(
                matches!(refused, Err(KError::UserDenied)),
                "{request}: {refused:?}"
            );
            assert_eq!(
                rig.approver.requests().len(),
                asked + 1,
                "{request} did not ask"
            );
        }
    }
}

#[tokio::test]
async fn agent_forwards_expire_within_the_cap() {
    let rig = Rig::new(ScriptedApprover::denying());
    let mut request = local("127.0.0.1");
    request["ttl_minutes"] = json!(u32::MAX);
    let id = rig.call(ToolName::ForwardOpen, request).await.unwrap();
    let id = id.as_str().expect("a forward id").to_owned();
    let latest = Utc::now() + chrono::Duration::minutes(i64::from(MAX_FORWARD_TTL_MINUTES));
    let forward = rig
        .fake
        .forwards
        .list()
        .into_iter()
        .find(|forward| forward.id.to_string() == id)
        .expect("the agent's forward");
    assert_eq!(forward.spec.created_by.as_deref(), Some(CLIENT));
    let expires = forward.spec.expires_at.expect("agent forwards expire");
    assert!(expires <= latest, "{expires} is past {latest}");
}

#[tokio::test]
async fn agents_close_only_the_forwards_they_opened() {
    let rig = Rig::new(ScriptedApprover::denying());
    let users = json!({"forward": POSTGRES_TUNNEL.to_string()});
    let refused = rig.call(ToolName::ForwardClose, users).await;
    assert!(
        matches!(refused, Err(KError::PolicyDenied(_))),
        "{refused:?}"
    );

    let theirs = rig
        .call_as("other-client", ToolName::ForwardOpen, local("127.0.0.1"))
        .await
        .unwrap();
    let refused = rig
        .call(ToolName::ForwardClose, json!({"forward": theirs}))
        .await;
    assert!(
        matches!(refused, Err(KError::PolicyDenied(_))),
        "{refused:?}"
    );

    let ours = rig
        .call(ToolName::ForwardOpen, local("127.0.0.1"))
        .await
        .unwrap();
    rig.call(ToolName::ForwardClose, json!({"forward": ours}))
        .await
        .unwrap();
}
