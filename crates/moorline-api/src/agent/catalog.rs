//! The MCP tool catalog: name, description and input schema of every tool, in
//! [`ToolName::ALL`] order. The app serves it to the bridge (IPC `ListTools`), so the bridge
//! and the app can never disagree on a schema.

use super::service::ToolName;
use super::tools::*;
use schemars::schema_for;
use serde::{Deserialize, Serialize};

/// One MCP tool as listed to the client.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: ToolName,
    pub description: String,
    /// JSON Schema of the request: always an object.
    pub input_schema: serde_json::Value,
}

/// Every tool, in MCP order.
pub fn tool_catalog() -> Vec<ToolInfo> {
    ToolName::ALL
        .into_iter()
        .map(|name| ToolInfo {
            name,
            description: description(name).to_owned(),
            input_schema: input_schema(name),
        })
        .collect()
}

fn description(tool: ToolName) -> &'static str {
    match tool {
        ToolName::HostsList => {
            "List saved hosts you may use: id, label, address, mode. Filter by tag or text."
        }
        ToolName::HostStatus => {
            "OS, uptime, load, memory, disks and whether docker/systemd exist. Start here."
        }
        ToolName::Exec => {
            "Run a shell command. Long runs turn into a job (poll job_status); output keeps head and tail."
        }
        ToolName::JobStatus => {
            "Output and state of a background job. Pass stdout_next/stderr_next back to continue."
        }
        ToolName::JobCancel => "Stop a background job and kill its remote processes.",
        ToolName::FsList => "List a remote directory, paged by cursor.",
        ToolName::FsRead => {
            "Read a remote file by lines. sha256 is set when the whole file came back."
        }
        ToolName::FsWrite => {
            "Write a remote file atomically (up to 1 MiB). Pass expect_sha256 from fs_read to keep others' changes."
        }
        ToolName::FsOp => "mkdir, remove, rename or chmod a remote path.",
        ToolName::Transfer => {
            "Copy files between hosts, or between a host and this computer. Returns a transfer id."
        }
        ToolName::TransferStatus => "Progress of a transfer.",
        ToolName::DockerPs => "Containers on a host; all=true includes stopped ones.",
        ToolName::DockerLogs => "Logs of a container: tail, since, grep.",
        ToolName::DockerContainerAction => {
            "start, stop, restart, pause, unpause or remove a container."
        }
        ToolName::DockerImages => "Images on a host.",
        ToolName::DockerImageAction => "pull, push, remove, tag, build or prune images.",
        ToolName::DockerCompose => {
            "docker compose up, down, ps, logs, pull, restart or config in a project directory."
        }
        ToolName::DockerImageTransfer => {
            "Copy an image to another host (docker save | docker load), no registry. Returns a job."
        }
        ToolName::ServiceStatus => "State of a systemd unit and its recent log.",
        ToolName::ServiceAction => {
            "start, stop, restart, reload, enable or disable a systemd unit."
        }
        ToolName::Logs => "journald (optionally one unit) or a log file: since, lines, grep.",
        ToolName::ForwardOpen => {
            "Open a port forward (local, remote or SOCKS). It closes itself after ttl_minutes."
        }
        ToolName::ForwardList => "Port forwards you may see.",
        ToolName::ForwardClose => "Close a port forward you opened.",
        ToolName::AuditTail => "Recent agent actions from the audit log.",
    }
}

fn input_schema(tool: ToolName) -> serde_json::Value {
    let schema = match tool {
        ToolName::HostsList => schema_for!(HostsListReq),
        ToolName::HostStatus | ToolName::DockerImages => schema_for!(HostReq),
        ToolName::Exec => schema_for!(ExecReq),
        ToolName::JobStatus => schema_for!(JobStatusReq),
        ToolName::JobCancel => schema_for!(JobReq),
        ToolName::FsList => schema_for!(FsListReq),
        ToolName::FsRead => schema_for!(FsReadReq),
        ToolName::FsWrite => schema_for!(FsWriteReq),
        ToolName::FsOp => schema_for!(FsOpReq),
        ToolName::Transfer => schema_for!(TransferReq),
        ToolName::TransferStatus => schema_for!(TransferStatusReq),
        ToolName::DockerPs => schema_for!(DockerPsReq),
        ToolName::DockerLogs => schema_for!(DockerLogsReq),
        ToolName::DockerContainerAction => schema_for!(DockerContainerReq),
        ToolName::DockerImageAction => schema_for!(DockerImageReq),
        ToolName::DockerCompose => schema_for!(DockerComposeReq),
        ToolName::DockerImageTransfer => schema_for!(DockerImageTransferReq),
        ToolName::ServiceStatus => schema_for!(ServiceReq),
        ToolName::ServiceAction => schema_for!(ServiceActionReq),
        ToolName::Logs => schema_for!(LogsReq),
        ToolName::ForwardOpen => schema_for!(ForwardOpenReq),
        ToolName::ForwardList => schema_for!(ForwardListReq),
        ToolName::ForwardClose => schema_for!(ForwardCloseReq),
        ToolName::AuditTail => schema_for!(AuditTailReq),
    };
    schema.to_value()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    /// Longest tool description; MCP clients show it to the model on every turn.
    const MAX_DESCRIPTION_CHARS: usize = 120;

    #[test]
    fn catalog_lists_every_tool_in_order_with_a_short_description() {
        let catalog = tool_catalog();
        let names: Vec<_> = catalog.iter().map(|t| t.name).collect();
        assert_eq!(names, ToolName::ALL);
        for tool in &catalog {
            let len = tool.description.chars().count();
            assert!(
                len > 0 && len <= MAX_DESCRIPTION_CHARS,
                "{}: {len}",
                tool.name
            );
        }
    }

    /// A model must never be forced to send a flag or a list: every such field has a default.
    fn assert_nothing_optional_is_required(node: &Value, tool: ToolName) {
        if let (Some(properties), Some(required)) = (node.get("properties"), node.get("required")) {
            for name in required.as_array().into_iter().flatten() {
                let name = name.as_str().unwrap_or_default();
                let kind = &properties[name]["type"];
                assert!(
                    kind != "boolean" && kind != "array",
                    "{tool}: `{name}` ({kind}) is required"
                );
            }
        }
        match node {
            Value::Object(map) => map
                .values()
                .for_each(|v| assert_nothing_optional_is_required(v, tool)),
            Value::Array(items) => items
                .iter()
                .for_each(|v| assert_nothing_optional_is_required(v, tool)),
            _ => {}
        }
    }

    #[test]
    fn input_schemas_are_objects_that_require_no_flags_or_lists() {
        for tool in tool_catalog() {
            assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
            assert_nothing_optional_is_required(&tool.input_schema, tool.name);
        }
        let exec = &tool_catalog()[2];
        assert_eq!(exec.name, ToolName::Exec);
        assert_eq!(exec.input_schema["required"], json!(["host", "command"]));
    }

    #[test]
    #[should_panic(expected = "`sudo` (\"boolean\") is required")]
    fn the_required_check_catches_a_required_flag() {
        let schema = json!({
            "type": "object",
            "properties": {"sudo": {"type": "boolean"}},
            "required": ["sudo"]
        });
        assert_nothing_optional_is_required(&schema, ToolName::Exec);
    }

    fn parses<T: DeserializeOwned>(minimal: Value) {
        if let Err(e) = serde_json::from_value::<T>(minimal.clone()) {
            panic!("{minimal} → {e}");
        }
    }

    #[test]
    fn minimal_requests_deserialize() {
        let job = "7f0c2d2e-0000-4000-8000-000000000001";
        parses::<HostsListReq>(json!({}));
        parses::<HostReq>(json!({"host": "web"}));
        parses::<ExecReq>(json!({"host": "web", "command": "uptime"}));
        parses::<JobStatusReq>(json!({"job": job}));
        parses::<JobReq>(json!({"job": job}));
        parses::<FsListReq>(json!({"host": "web", "path": "/srv"}));
        parses::<FsReadReq>(json!({"host": "web", "path": "/etc/hosts"}));
        parses::<FsWriteReq>(json!({"host": "web", "path": "/tmp/a", "content": "x"}));
        parses::<FsOpReq>(json!({"host": "web", "op": {"op": "remove", "path": "/tmp/a"}}));
        parses::<TransferReq>(json!({
            "source": {"type": "remote", "host": "web", "path": "/srv/a"},
            "destination": {"type": "local", "path": "C:/Users/me/a"}
        }));
        parses::<TransferStatusReq>(json!({"transfer": job}));
        parses::<DockerPsReq>(json!({"host": "web"}));
        parses::<DockerLogsReq>(json!({"host": "web", "container": "api"}));
        parses::<DockerContainerReq>(
            json!({"host": "web", "container": "api", "action": "restart"}),
        );
        parses::<DockerImageReq>(json!({"host": "web", "action": {"action": "prune"}}));
        parses::<DockerComposeReq>(
            json!({"host": "web", "project_dir": "/srv/app", "action": "up"}),
        );
        parses::<DockerImageTransferReq>(json!({"from": "a", "to": "b", "image": "app:1"}));
        parses::<ServiceReq>(json!({"host": "web", "unit": "nginx.service"}));
        parses::<ServiceActionReq>(json!({"host": "web", "unit": "nginx", "action": "reload"}));
        parses::<LogsReq>(json!({"host": "web", "source": {"source": "journal"}}));
        parses::<ForwardOpenReq>(json!({
            "host": "web",
            "kind": {"type": "local", "bind_addr": "127.0.0.1", "bind_port": 8080,
                     "target_host": "localhost", "target_port": 80}
        }));
        parses::<ForwardListReq>(json!({}));
        parses::<ForwardCloseReq>(json!({"forward": job}));
        parses::<AuditTailReq>(json!({}));
    }
}
