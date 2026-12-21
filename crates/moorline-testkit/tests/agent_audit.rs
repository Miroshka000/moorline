//! Every fake agent call leaves an audit record, also when it fails before the policy decides.

use moorline_api::agent::*;
use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::model::AuditOutcome;
use moorline_testkit::fixtures::ids;
use moorline_testkit::{AutoInteraction, FakeCore};
use serde_json::json;
use std::sync::Arc;

fn cx() -> CallContext {
    CallContext {
        client: "audit-test".into(),
    }
}

/// The newest audit record: its tool and outcome.
async fn last_record(core: &FakeCore) -> (String, AuditOutcome) {
    let entries = core.core.audit.tail(1, None).await.unwrap();
    let entry = entries.first().expect("an audit record");
    (entry.record.tool.clone(), entry.record.outcome.clone())
}

#[tokio::test]
async fn fs_op_without_a_session_is_audited() {
    // `staging` has no trusted host key, and a refusing interaction rejects the new one.
    let core = FakeCore::builder()
        .interaction(Arc::new(AutoInteraction::refusing()))
        .build();
    let req: FsOpReq = serde_json::from_value(json!({
        "host": "staging",
        "op": {"op": "mkdir", "path": "/tmp/r3-infra-audit"},
    }))
    .unwrap();
    core.core.agent.fs_op(&cx(), req).await.unwrap_err();
    let (tool, outcome) = last_record(&core).await;
    assert_eq!(tool, ToolName::FsOp.as_str());
    assert!(matches!(outcome, AuditOutcome::Error { .. }), "{outcome:?}");
}

#[tokio::test]
async fn forward_close_of_a_deleted_host_is_audited() {
    let core = FakeCore::builder().build();
    let spec = ForwardSpec {
        host: ids::WEB_1,
        kind: ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
        },
        auto_start: false,
        label: None,
        created_by: Some(cx().client),
        expires_at: None,
    };
    let forward = core.core.forwards.open(spec).await.unwrap();
    core.core.hosts.delete_host(ids::WEB_1).await.unwrap();
    let req = ForwardCloseReq { forward };
    core.core.agent.forward_close(&cx(), req).await.unwrap_err();
    let (tool, outcome) = last_record(&core).await;
    assert_eq!(tool, ToolName::ForwardClose.as_str());
    assert!(matches!(outcome, AuditOutcome::Error { .. }), "{outcome:?}");
}
