use super::*;
use crate::agent::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[test]
fn catalog_lists_every_tool_in_order() {
    let catalog = tool_catalog();
    let names: Vec<_> = catalog.iter().map(|t| t.name).collect();
    assert_eq!(names, ToolName::ALL);
    for tool in &catalog {
        assert_eq!(tool.description, tool.name.description());
    }
}

#[test]
fn defaults_and_caps_reach_the_schema_as_numbers() {
    let exec = ToolName::Exec.input_schema();
    let exec_props = &exec["properties"];
    assert_eq!(
        exec_props["timeout_secs"]["default"],
        DEFAULT_EXEC_TIMEOUT_SECS
    );
    assert_eq!(
        exec_props["background_after_secs"]["default"],
        DEFAULT_BACKGROUND_AFTER_SECS
    );
    let list = ToolName::FsList.input_schema();
    assert_eq!(list["properties"]["limit"]["default"], DEFAULT_LIST_LIMIT);
    assert_eq!(list["properties"]["limit"]["maximum"], MAX_LIST_LIMIT);
    let forward = ToolName::ForwardOpen.input_schema();
    assert_eq!(
        forward["properties"]["ttl_minutes"]["maximum"],
        MAX_FORWARD_TTL_MINUTES
    );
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
    assert_eq!(
        ToolName::Exec.input_schema()["required"],
        json!(["host", "command"])
    );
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

#[test]
fn shell_syntax_in_identifiers_is_rejected_before_any_tool_runs() {
    let rejected = [
        serde_json::from_value::<ServiceReq>(json!({"host": "web", "unit": "x; reboot"})).is_err(),
        serde_json::from_value::<DockerLogsReq>(json!({"host": "web", "container": "$(id)"}))
            .is_err(),
        serde_json::from_value::<FsReadReq>(json!({"host": "web", "path": "etc/passwd"})).is_err(),
        serde_json::from_value::<DockerImageReq>(
            json!({"host": "web", "action": {"action": "pull", "image": "app;reboot"}}),
        )
        .is_err(),
        serde_json::from_value::<LogsReq>(
            json!({"host": "web", "source": {"source": "journal"}, "since": "1h; reboot"}),
        )
        .is_err(),
    ];
    assert!(rejected.iter().all(|r| *r), "{rejected:?}");
}
