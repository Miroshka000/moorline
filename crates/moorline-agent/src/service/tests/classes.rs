//! The class every structured tool call gets (ARCHITECTURE §5, "Классы вызовов"), seen in the
//! approval requests of a host in Ask mode, where everything but Read asks.

use super::rig::Rig;
use moorline_api::agent::{ToolClass, ToolName};
use moorline_testkit::ScriptedApprover;
use serde_json::{Value, json};

fn op(op: Value) -> Value {
    json!({"host": "web-2", "op": op})
}

fn table() -> Vec<(ToolName, Value, Option<ToolClass>)> {
    use ToolClass::{Dangerous, Exec, Write};
    let host = |extra: Value| {
        let mut req = json!({"host": "web-2"});
        req.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        req
    };
    let local_forward = |addr: &str| json!({"kind": {"type": "local", "bind_addr": addr, "bind_port": 0, "target_host": "db", "target_port": 5432}});
    vec![
        (ToolName::FsList, host(json!({"path": "/srv"})), None),
        (
            ToolName::FsRead,
            host(json!({"path": "/etc/hostname"})),
            None,
        ),
        (
            ToolName::FsWrite,
            host(json!({"path": "/tmp/a", "content": "x"})),
            Some(Write),
        ),
        (
            ToolName::FsWrite,
            host(json!({"path": "/tmp/b", "content": "x", "mode": 0o4755})),
            Some(Dangerous),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "mkdir", "path": "/tmp/d"})),
            Some(Write),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "chmod", "path": "/tmp/a", "mode": 0o755})),
            Some(Write),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "chmod", "path": "/tmp/a", "mode": 0o2755})),
            Some(Dangerous),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "rename", "from": "/srv/www/index.html", "to": "/srv/www/i.html"})),
            Some(Write),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "rename", "from": "/srv/releases/1", "to": "/srv/r1"})),
            Some(Exec),
        ),
        (
            ToolName::FsOp,
            op(json!({"op": "remove", "path": "/srv/releases/2", "recursive": true})),
            Some(Dangerous),
        ),
        (
            ToolName::DockerContainerAction,
            host(json!({"container": "web", "action": "restart"})),
            Some(Write),
        ),
        (
            ToolName::DockerContainerAction,
            host(json!({"container": "web", "action": "stop"})),
            Some(Dangerous),
        ),
        (
            ToolName::DockerContainerAction,
            host(json!({"container": "web", "action": "remove"})),
            Some(Dangerous),
        ),
        (
            ToolName::DockerImageAction,
            host(json!({"action": {"action": "pull", "image": "app:1"}})),
            Some(Write),
        ),
        (
            ToolName::DockerImageAction,
            host(json!({"action": {"action": "build", "context_dir": "/srv/www", "tag": "app:2"}})),
            Some(Exec),
        ),
        (
            ToolName::DockerImageAction,
            host(json!({"action": {"action": "prune"}})),
            Some(Dangerous),
        ),
        (
            ToolName::DockerCompose,
            host(json!({"project_dir": "/srv/www", "action": "ps"})),
            None,
        ),
        (
            ToolName::DockerCompose,
            host(json!({"project_dir": "/srv/www", "action": "up"})),
            Some(Write),
        ),
        (
            ToolName::DockerCompose,
            host(json!({"project_dir": "/srv/www", "action": "down"})),
            Some(Dangerous),
        ),
        (
            ToolName::ServiceAction,
            host(json!({"unit": "nginx", "action": "reload"})),
            Some(Write),
        ),
        (
            ToolName::ServiceAction,
            host(json!({"unit": "nginx", "action": "disable"})),
            Some(Dangerous),
        ),
        (
            ToolName::ForwardOpen,
            host(local_forward("127.0.0.1")),
            Some(Write),
        ),
        (
            ToolName::ForwardOpen,
            host(local_forward("0.0.0.0")),
            Some(Dangerous),
        ),
        (ToolName::Exec, host(json!({"command": "df -h"})), None),
        (
            ToolName::Exec,
            host(json!({"command": "make build"})),
            Some(Exec),
        ),
        (
            ToolName::Exec,
            host(json!({"command": "rm -rf /srv/www"})),
            Some(Dangerous),
        ),
    ]
}

#[tokio::test]
async fn every_structured_call_gets_the_class_of_the_table() {
    for (tool, params, class) in table() {
        let rig = Rig::with(ScriptedApprover::denying());
        // The call itself may fail on the fake host: only the question matters here.
        let _answer = rig.call("t", tool, params.clone()).await;
        let asked = rig.approver.requests();
        match class {
            None => assert!(asked.is_empty(), "{tool} {params}: asked {asked:?}"),
            Some(class) => {
                assert_eq!(asked.len(), 1, "{tool} {params}");
                assert_eq!(asked[0].class, class, "{tool} {params}");
            }
        }
    }
}
