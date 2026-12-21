//! e2e on the testenv: shell syntax in any field of any tool runs nothing extra. Every payload
//! would create a marker file if a shell read it as code; it goes through each tool, over
//! `moorline-ssh` and `moorline-sftp`, to users whose login shell is bash, fish and tcsh (the
//! login shell reads every command line before `/bin/sh` does). Then no marker may exist.
//! Validated fields must refuse the injection corpus of `moorline-api` before anything runs.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored

mod support;

use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::corpus;
use serde_json::json;
use support::injection::{calls, payloads};
use support::{E2e, FISH, TARGET_A, TARGET_B, TCSH};

/// A working folder named after the payload: `cd` must land exactly there, in every login shell.
async fn cwd_reaches_the_folder(e2e: &E2e, host: &str, dir: &str, payload: &str) {
    if payload.contains(['\n', '\r']) {
        return;
    }
    let folder = format!("{dir}/{payload}-dir");
    let mkdir = json!({"host": host, "op": {"op": "mkdir", "path": folder, "recursive": true}});
    e2e.call(ToolName::FsOp, mkdir).await.unwrap();
    let pwd = json!({"host": host, "command": "pwd -P", "cwd": folder});
    let pwd = e2e.call(ToolName::Exec, pwd).await.unwrap();
    assert_eq!(
        pwd["stdout"].as_str(),
        Some(format!("{folder}\n").as_str()),
        "{host}: {payload:?}: {pwd}"
    );
    let cat = json!({"host": host, "command": "cat", "stdin": payload, "cwd": folder});
    let cat = e2e.call(ToolName::Exec, cat).await.unwrap();
    assert_eq!(
        cat["stdout"].as_str(),
        Some(payload),
        "{host}: {payload:?}: {cat}"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn no_field_of_any_tool_runs_a_payload() {
    let e2e = E2e::start(ScriptedApprover::allowing()).await;
    let run = uuid::Uuid::new_v4().simple().to_string()[..10].to_owned();
    let mark_prefix = format!("/tmp/i3-inj-mark-{run}");
    for host in [TARGET_A, FISH, TCSH] {
        let dir = format!("/tmp/i3-inj-{run}-{host}");
        for payload in payloads(&mark_prefix) {
            cwd_reaches_the_folder(&e2e, host, &dir, &payload).await;
            for (tool, params) in calls(host, &dir, &payload) {
                // Most of these fail (no such container, unit or file): only what runs matters.
                let _ = e2e.call(tool, params).await;
            }
        }
        let remove = json!({"host": host, "op": {"op": "remove", "path": dir, "recursive": true}});
        e2e.call(ToolName::FsOp, remove).await.unwrap();
    }
    for server in [TARGET_A, TARGET_B] {
        let leftovers = e2e
            .sh(
                server,
                &format!("ls -d {mark_prefix}-* /tmp/i3-inj-{run}-* 2>/dev/null; true"),
            )
            .await;
        assert_eq!(
            leftovers.stdout, "",
            "{server}: a payload ran or a folder was left"
        );
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn validated_fields_refuse_the_corpus_before_anything_runs() {
    let e2e = E2e::start(ScriptedApprover::allowing()).await;
    let before = e2e.fake.core.audit.tail(100, None).await.unwrap().len();
    for bad in corpus::all() {
        let fields = [
            (
                ToolName::ServiceStatus,
                json!({"host": TARGET_A, "unit": bad}),
            ),
            (
                ToolName::DockerLogs,
                json!({"host": TARGET_A, "container": bad}),
            ),
            (
                ToolName::DockerLogs,
                json!({"host": TARGET_A, "container": "ticker", "since": bad}),
            ),
            (
                ToolName::DockerImageAction,
                json!({"host": TARGET_A, "action": {"action": "pull", "image": bad}}),
            ),
            (
                ToolName::DockerCompose,
                json!({"host": TARGET_A, "project_dir": "/srv/compose-demo", "action": "ps", "services": [bad]}),
            ),
            (
                ToolName::Logs,
                json!({"host": TARGET_A, "source": {"source": "journal", "unit": bad}}),
            ),
            (ToolName::FsRead, json!({"host": TARGET_A, "path": bad})),
        ];
        for (tool, params) in fields {
            let result = e2e.call(tool, params.clone()).await;
            assert!(
                matches!(result, Err(KError::Invalid(_))),
                "{tool} {params}: {result:?}"
            );
        }
    }
    let after = e2e.fake.core.audit.tail(100, None).await.unwrap().len();
    assert_eq!(
        after, before,
        "a request that does not parse reaches no tool"
    );
}
