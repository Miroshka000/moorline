//! e2e on the testenv: shell syntax in any field of any tool runs nothing extra. Every payload
//! would create a marker file if a shell read it as code; it goes through each tool on a host
//! whose commands reach `/bin/sh` (bash user) and on hosts whose plain commands reach the login
//! shell as is (fish and tcsh users). Then no marker may exist. Validated fields must refuse the
//! injection corpus of `moorline-api` before anything runs.
//!
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored

mod support;

use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::corpus;
use serde_json::{Value, json};
use support::{E2e, FISH, TARGET_A, TARGET_B, TCSH};

/// Templates of strings that run `touch {m}` when a shell reads them as code.
const PAYLOADS: &[&str] = &[
    "x; touch {m}",
    "$(touch {m})",
    "`touch {m}`",
    "x\ntouch {m}",
    "x\r\ntouch {m}",
    "x'; touch {m}; echo '",
    "x\"; touch {m}; echo \"",
    "x | touch {m}",
    "x && touch {m}",
    "x || touch {m}",
    "\\'; touch {m}; \\'",
    "x\\",
    "x;touch${IFS}{m}",
    "--output={m}",
    "-o{m}",
];

/// The payloads, each with its own marker below `mark`.
fn payloads(mark: &str) -> Vec<String> {
    PAYLOADS
        .iter()
        .enumerate()
        .map(|(n, template)| template.replace("{m}", &format!("{mark}-{n}")))
        .collect()
}

/// Every tool field a payload can reach on `host`; folders and files go under `dir`.
fn calls(host: &str, dir: &str, payload: &str) -> Vec<(ToolName, Value)> {
    let path = format!("{dir}/{payload}");
    let folder = format!("{path}-dir");
    let moved = format!("{path}-moved");
    let op = |op: Value| json!({"host": host, "op": op});
    vec![
        (
            ToolName::FsWrite,
            json!({"host": host, "path": path, "content": payload, "create_dirs": true}),
        ),
        (ToolName::FsRead, json!({"host": host, "path": path})),
        (
            ToolName::FsList,
            json!({"host": host, "path": dir, "show_hidden": true}),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "chmod", "path": path, "mode": 0o640})),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "rename", "from": path, "to": moved})),
        ),
        (
            ToolName::Logs,
            json!({"host": host, "source": {"source": "file", "path": moved}, "grep": payload}),
        ),
        (
            ToolName::Logs,
            json!({"host": host, "source": {"source": "journal", "unit": payload}}),
        ),
        (
            ToolName::Logs,
            json!({"host": host, "source": {"source": "journal"}, "since": payload}),
        ),
        (
            ToolName::Logs,
            json!({"host": host, "source": {"source": "journal"}, "lines": 1, "grep": payload}),
        ),
        (
            ToolName::DockerLogs,
            json!({"host": host, "container": payload}),
        ),
        (
            ToolName::DockerLogs,
            json!({"host": host, "container": "ticker", "tail": 1, "grep": payload}),
        ),
        (
            ToolName::DockerContainerAction,
            json!({"host": host, "container": payload, "action": "restart"}),
        ),
        (
            ToolName::DockerImageAction,
            json!({"host": host, "action": {"action": "pull", "image": payload}}),
        ),
        (
            ToolName::DockerImageAction,
            json!({"host": host, "action": {"action": "build", "context_dir": folder, "tag": "p6-inj:1", "dockerfile": format!("{folder}/{payload}")}}),
        ),
        (
            ToolName::DockerCompose,
            json!({"host": host, "project_dir": folder, "action": "ps"}),
        ),
        (
            ToolName::DockerCompose,
            json!({"host": host, "project_dir": folder, "action": "ps", "services": [payload]}),
        ),
        (
            ToolName::ServiceStatus,
            json!({"host": host, "unit": payload}),
        ),
        (
            ToolName::ServiceAction,
            json!({"host": host, "unit": payload, "action": "restart"}),
        ),
        (
            ToolName::HostsList,
            json!({"tag": payload, "query": payload}),
        ),
        (ToolName::HostStatus, json!({"host": payload})),
        (
            ToolName::ForwardOpen,
            json!({"host": host, "kind": {"type": "local", "bind_addr": payload, "bind_port": 0, "target_host": payload, "target_port": 80}}),
        ),
        (
            ToolName::DockerImageTransfer,
            json!({"from": host, "to": host, "image": payload}),
        ),
    ]
}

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
    let mark_prefix = format!("/tmp/p6-inj-mark-{run}");
    for host in [TARGET_A, FISH, TCSH] {
        let dir = format!("/tmp/p6-inj-{run}-{host}");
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
                &format!("ls -d {mark_prefix}-* /tmp/p6-inj-{run}-* 2>/dev/null; true"),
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
