//! The injection payloads and every tool field they go through, for `testenv_injection`.

use moorline_api::agent::ToolName;
use serde_json::{Value, json};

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
pub fn payloads(mark: &str) -> Vec<String> {
    PAYLOADS
        .iter()
        .enumerate()
        .map(|(n, template)| template.replace("{m}", &format!("{mark}-{n}")))
        .collect()
}

/// Every tool field a payload can reach on `host`; folders and files go under `dir`.
pub fn calls(host: &str, dir: &str, payload: &str) -> Vec<(ToolName, Value)> {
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
