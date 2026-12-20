use super::*;
use crate::agent::*;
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
    parses::<DockerContainerReq>(json!({"host": "web", "container": "api", "action": "restart"}));
    parses::<DockerImageReq>(json!({"host": "web", "action": {"action": "prune"}}));
    parses::<DockerComposeReq>(json!({"host": "web", "project_dir": "/srv/app", "action": "up"}));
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
